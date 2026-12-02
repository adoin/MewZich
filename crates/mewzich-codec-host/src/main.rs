//! Native libraries execute only in this opt-in helper, never in the GUI process.
//! Process isolation is crash containment, NOT a permissions/security sandbox.
use libloading::Library;
use mewzich_decoder_sdk::{ABI_VERSION, AbiHeader, DecoderApiV1, ENTRY_POINT, StreamInfo};
use std::{
    ffi::{CString, c_char, c_void},
    io::{self, Write},
    path::Path,
    ptr::NonNull,
};

struct Loaded {
    _library: Library,
    api: DecoderApiV1,
}
impl Loaded {
    fn open(path: &Path) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|_| "解码器文件不存在")?;
        #[cfg(target_os = "windows")]
        let library: Library = unsafe {
            // Search dependencies next to the explicitly selected DLL and in
            // normal safe system directories, not the application's CWD.
            libloading::os::windows::Library::load_with_flags(&path, 0x100 | 0x1000)
                .map_err(|_| "无法加载 DLL：请检查系统架构和依赖库")?
                .into()
        };
        #[cfg(not(target_os = "windows"))]
        let library = unsafe {
            Library::new(&path).map_err(|_| "无法加载动态库：请检查系统架构和依赖库")?
        };
        let entry =
            unsafe { library.get::<unsafe extern "C" fn() -> *const DecoderApiV1>(ENTRY_POINT) }
                .map_err(|_| "此库没有 MewZich 解码器入口，不能直接导入")?;
        let pointer =
            NonNull::new(unsafe { entry() } as *mut DecoderApiV1).ok_or("解码器接口为空")?;
        let header = unsafe { pointer.as_ptr().cast::<AbiHeader>().read_unaligned() };
        if header.abi_version != ABI_VERSION
            || (header.struct_size as usize) < size_of::<DecoderApiV1>()
        {
            return Err("解码器 ABI 版本或架构不兼容".into());
        }
        let api = unsafe { pointer.as_ptr().read_unaligned() };
        if api.open.is_none() || api.read.is_none() || api.close.is_none() {
            return Err("解码器缺少必需的函数".into());
        }
        let loaded = Self {
            _library: library,
            api,
        };
        // Validate metadata during every load, before accepting any input file.
        loaded.metadata()?;
        Ok(loaded)
    }
    fn metadata(&self) -> Result<(String, String, String), String> {
        unsafe {
            Ok((
                bounded_text(self.api.id, 96)?,
                bounded_text(self.api.display_name, 128)?,
                bounded_text(self.api.extensions, 512)?,
            ))
        }
    }
}
unsafe fn bounded_text(pointer: *const c_char, limit: usize) -> Result<String, String> {
    if pointer.is_null() {
        return Err("解码器元数据为空".into());
    }
    let mut bytes = Vec::new();
    for index in 0..=limit {
        let byte = unsafe { pointer.add(index).read() } as u8;
        if byte == 0 {
            return String::from_utf8(bytes).map_err(|_| "解码器元数据不是 UTF-8".into());
        }
        if index == limit {
            break;
        }
        bytes.push(byte);
    }
    Err("解码器元数据超过上限".into())
}
fn quote(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            c if c.is_control() => {
                use std::fmt::Write;
                let _ = write!(result, "\\u{:04x}", c as u32);
            }
            c => result.push(c),
        }
    }
    result.push('"');
    result
}
struct Handle<'a> {
    loaded: &'a Loaded,
    pointer: *mut c_void,
}
impl Drop for Handle<'_> {
    fn drop(&mut self) {
        if let Some(close) = self.loaded.api.close {
            unsafe {
                close(self.pointer);
            }
        }
    }
}
fn decode(loaded: &Loaded, path: &Path, seek_ms: u64) -> Result<(), String> {
    let path = path.canonicalize().map_err(|_| "音频文件不存在")?;
    let path = CString::new(path.to_str().ok_or("音频路径不能转换为 UTF-8")?)
        .map_err(|_| "音频路径包含无效字符")?;
    let mut info = StreamInfo::default();
    let open = loaded.api.open.ok_or("解码器缺少 open")?;
    let pointer = unsafe { open(path.as_ptr(), &mut info) };
    if pointer.is_null() {
        return Err("该解码器不能打开此音频".into());
    }
    let handle = Handle { loaded, pointer };
    if !info.valid() {
        return Err("解码器返回不支持的 PCM 参数".into());
    }
    if seek_ms > 0 {
        let seek = loaded.api.seek.ok_or("此解码器不支持定位")?;
        if unsafe { seek(handle.pointer, seek_ms) } < 0 {
            return Err("解码器定位失败".into());
        }
    }
    let stdout = io::stdout();
    let mut output = io::BufWriter::with_capacity(64 * 1024, stdout.lock());
    output
        .write_all(&info.to_header().map_err(|_| "PCM 参数无效")?)
        .and_then(|_| output.flush())
        .map_err(|_| "播放器已关闭解码管道")?;
    let mut samples = vec![0_f32; info.chunk_samples()];
    let mut bytes = vec![0_u8; samples.len() * 4];
    let read = loaded.api.read.ok_or("解码器缺少 read")?;
    loop {
        let count = unsafe { read(handle.pointer, samples.as_mut_ptr(), samples.len()) };
        if count == 0 {
            break;
        }
        if count < 0
            || count as usize > samples.len()
            || count as usize % usize::from(info.channels) != 0
        {
            return Err("解码器返回错误或无效的音频帧数量".into());
        }
        for (sample, bytes) in samples[..count as usize]
            .iter()
            .zip(bytes.chunks_exact_mut(4))
        {
            if !sample.is_finite() {
                return Err("解码器输出了无效 PCM 数值".into());
            }
            bytes.copy_from_slice(&sample.to_le_bytes());
        }
        output
            .write_all(&bytes[..count as usize * 4])
            .map_err(|_| "播放器已关闭解码管道")?;
    }
    output.flush().map_err(|_| "PCM 管道关闭".to_string())
}
fn run() -> Result<(), String> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let operation = arguments
        .first()
        .and_then(|s| s.to_str())
        .ok_or("需要 --probe 或 --decode")?;
    let library = arguments.get(1).ok_or("缺少解码器路径")?;
    let loaded = Loaded::open(Path::new(library))?;
    match operation {
        "--probe" if arguments.len() == 2 => {
            let (id, name, extensions) = loaded.metadata()?;
            println!(
                "{{\"abi_version\":1,\"id\":{},\"name\":{},\"extensions\":{}}}",
                quote(&id),
                quote(&name),
                quote(&extensions)
            );
            Ok(())
        }
        "--decode" if (3..=4).contains(&arguments.len()) => {
            let position = arguments
                .get(3)
                .map(|n| {
                    n.to_str()
                        .and_then(|n| n.parse::<u64>().ok())
                        .ok_or("无效的定位时间")
                })
                .transpose()?
                .unwrap_or(0);
            decode(&loaded, Path::new(&arguments[2]), position)
        }
        _ => Err("无效的解码器宿主命令".into()),
    }
}
fn main() {
    if let Err(error) = run() {
        eprintln!("MewZich decoder host: {error}");
        std::process::exit(2);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_json_escapes_controls() {
        assert_eq!(quote("a\"\\\n"), "\"a\\\"\\\\\\n\"");
    }
}
