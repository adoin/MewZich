//! Codec-host smoke-test fixture: RIFF/WAVE PCM signed 16-bit via Decoder ABI v1.
//! Test-only; not shipped, packaged or published as a plugin.
use mewzich_decoder_sdk::{DecoderApiV1,StreamInfo,ABI_VERSION,F32_INTERLEAVED};
use std::{ffi::{c_char,c_void,CStr},fs::File,io::{Read,Seek,SeekFrom},ptr};

struct Wav { file:File,start:u64,frames:u64,position:u64,rate:u32,channels:u16 }
impl Wav {
    fn open(path:&str)->Option<Self> {
        let mut file=File::open(path).ok()?;let size=file.metadata().ok()?.len();let mut riff=[0;12];file.read_exact(&mut riff).ok()?;
        if &riff[..4]!=b"RIFF" || &riff[8..]!=b"WAVE" {return None;}
        let end=u64::from(u32::from_le_bytes(riff[4..8].try_into().ok()?))+8;
        if end>size || end<44 {return None;}
        let mut format=None;let mut data=None;
        for _ in 0..256 {
            let position=file.stream_position().ok()?;if position+8>end {break;}
            let mut header=[0;8];file.read_exact(&mut header).ok()?;
            let length=u64::from(u32::from_le_bytes(header[4..].try_into().ok()?));
            let next=position.checked_add(8)?.checked_add(length)?.checked_add(length%2)?;
            if next>end {return None;}
            match &header[..4] {
                b"fmt " if length>=16=>{
                    let mut fmt=[0;16];file.read_exact(&mut fmt).ok()?;
                    let encoding=u16::from_le_bytes(fmt[..2].try_into().ok()?);
                    let channels=u16::from_le_bytes(fmt[2..4].try_into().ok()?);
                    let rate=u32::from_le_bytes(fmt[4..8].try_into().ok()?);
                    let alignment=u16::from_le_bytes(fmt[12..14].try_into().ok()?);
                    let bits=u16::from_le_bytes(fmt[14..16].try_into().ok()?);
                    if encoding!=1 || bits!=16 || !(1..=32).contains(&channels) || !(8000..=768000).contains(&rate) || alignment!=channels*2 {return None;}
                    format=Some((rate,channels));
                }
                b"data"=>data=Some((position+8,length)),
                _=>{},
            }
            if format.is_some() && data.is_some(){break;}
            file.seek(SeekFrom::Start(next)).ok()?;
        }
        let (rate,channels)=format?;let (start,length)=data?;let frame_bytes=u64::from(channels)*2;
        if length==0 || length%frame_bytes!=0{return None;}
        file.seek(SeekFrom::Start(start)).ok()?;
        Some(Self{file,start,frames:length/frame_bytes,position:0,rate,channels})
    }
}
unsafe extern "C" fn open(path:*const c_char,info:*mut StreamInfo)->*mut c_void {
    if path.is_null() || info.is_null(){return ptr::null_mut();}
    let Ok(path)=unsafe{CStr::from_ptr(path)}.to_str()else{return ptr::null_mut()};
    let Some(wav)=Wav::open(path)else{return ptr::null_mut()};
    unsafe{info.write(StreamInfo{sample_rate:wav.rate,channels:wav.channels,sample_format:F32_INTERLEAVED,total_frames:wav.frames});}
    Box::into_raw(Box::new(wav)).cast()
}
unsafe extern "C" fn read(handle:*mut c_void,output:*mut f32,capacity:usize)->i64 {
    if handle.is_null() || output.is_null() || capacity>8192{return -1;}
    let wav=unsafe{&mut *handle.cast::<Wav>()};
    let frames=(capacity/usize::from(wav.channels)).min(wav.frames.saturating_sub(wav.position) as usize);
    if frames==0{return 0;}
    let count=frames*usize::from(wav.channels);let mut bytes=vec![0;count*2];
    if wav.file.read_exact(&mut bytes).is_err(){return -1;}
    for (index,bytes)in bytes.chunks_exact(2).enumerate(){
        let sample=i16::from_le_bytes([bytes[0],bytes[1]]) as f32/32768.;
        unsafe{output.add(index).write(sample);}
    }
    wav.position+=frames as u64;count as i64
}
unsafe extern "C" fn seek(handle:*mut c_void,milliseconds:u64)->i32 {
    if handle.is_null(){return -1;}
    let wav=unsafe{&mut *handle.cast::<Wav>()};
    let frame=milliseconds.saturating_mul(u64::from(wav.rate))/1000;let frame=frame.min(wav.frames);
    if wav.file.seek(SeekFrom::Start(wav.start+frame*u64::from(wav.channels)*2)).is_err(){return -1;}
    wav.position=frame;0
}
unsafe extern "C" fn close(handle:*mut c_void){if !handle.is_null(){drop(unsafe{Box::from_raw(handle.cast::<Wav>())});}}
static API:DecoderApiV1=DecoderApiV1{
    abi_version:ABI_VERSION,struct_size:size_of::<DecoderApiV1>() as u32,
    id:c"com.mewzich.wav-reference".as_ptr(),display_name:c"WAV PCM16 reference decoder".as_ptr(),extensions:c"wav".as_ptr(),
    open:Some(open),read:Some(read),seek:Some(seek),close:Some(close),
};
#[unsafe(no_mangle)]
pub extern "C" fn mewzich_decoder_v1()->*const DecoderApiV1{&API}
