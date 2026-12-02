use crate::{
    app::MusicApp,
    decoders::{DecoderChoice, Imported},
    theme::{self, Palette},
    view::caption,
    worker::Job,
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
pub enum ImportKind {
    Ffmpeg,
    Native,
    Audio,
}
impl MusicApp {
    pub fn apply_decoder_settings(&mut self) {
        if let Some(audio) = &mut self.audio {
            audio.set_decoders(self.prefs.decoders.clone());
        }
    }
    pub fn choose_decoder(&mut self, choice: DecoderChoice, cx: &mut Context<Self>) {
        self.prefs.decoders.choice = choice;
        self.apply_decoder_settings();
        self.save(cx);
        self.notify("解码器选择将在下一次打开歌曲时生效", false, cx);
    }
    pub fn pick_import(&mut self, kind: ImportKind, cx: &mut Context<Self>) {
        if self.busy {
            self.notify("正在处理请求，请稍后导入", false, cx);
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: matches!(kind, ImportKind::Ffmpeg),
            multiple: matches!(kind, ImportKind::Audio),
            prompt: Some(
                match kind {
                    ImportKind::Ffmpeg => "选择可信的 FFmpeg 文件夹或程序",
                    ImportKind::Native => "选择可信的 MewZich 原生解码器动态库",
                    ImportKind::Audio => "选择本地音频文件",
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| match paths.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |this, cx| {
                    let job = match kind {
                        ImportKind::Audio => Job::ImportLocalAudio(paths),
                        ImportKind::Ffmpeg => {
                            let Some(path) = paths.into_iter().next() else {
                                return;
                            };
                            Job::ImportFfmpeg(path)
                        }
                        ImportKind::Native => {
                            let Some(path) = paths.into_iter().next() else {
                                return;
                            };
                            Job::ImportNativeDecoder(path)
                        }
                    };
                    this.request(job, false, cx);
                });
            }
            Ok(Ok(None)) => {}
            _ => {
                let _ = this.update(cx, |this, cx| this.notify("无法打开文件选择器", true, cx));
            }
        })
        .detach();
    }
    pub fn imported_decoder(&mut self, imported: Imported, cx: &mut Context<Self>) {
        match imported {
            Imported::Ffmpeg(bundle) => self.prefs.decoders.ffmpeg = Some(bundle),
            Imported::Native(provider) => {
                if self.prefs.decoders.native.len() >= 16
                    && !self
                        .prefs
                        .decoders
                        .native
                        .iter()
                        .any(|p| p.id == provider.id)
                {
                    self.notify("最多导入 16 个原生解码器", true, cx);
                    return;
                }
                self.prefs.decoders.native.retain(|p| p.id != provider.id);
                self.prefs.decoders.native.push(provider);
            }
        }
        self.apply_decoder_settings();
        self.save(cx);
        self.notify("解码器已导入并完成探测，下次打开歌曲时可用", false, cx);
    }
    pub fn decoder_manager(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let settings = &self.prefs.decoders;
        theme::recessed(p).p_4().flex().flex_col().gap_3()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("解码器与本地音频"))
            .child(caption("内置：MP3、AAC/M4A、ALAC、FLAC、Vorbis/Ogg、WAV、AIFF。容器、编码和文件完整性仍需实际验证。",p))
            .child(caption(format!("当前音频：{}",self.decoder_status),p))
            .child(div().flex().flex_wrap().gap_3()
                .child(theme::button("decoder-auto","自动选择",p,settings.choice==DecoderChoice::Auto).py_2().text_sm().on_click(cx.listener(|this,_,_,cx|this.choose_decoder(DecoderChoice::Auto,cx))))
                .child(theme::button("decoder-builtin","仅内置",p,settings.choice==DecoderChoice::Builtin).py_2().text_sm().on_click(cx.listener(|this,_,_,cx|this.choose_decoder(DecoderChoice::Builtin,cx))))
                .child(theme::button("import-ffmpeg","导入 FFmpeg",p,false).py_2().text_sm().on_click(cx.listener(|this,_,_,cx|this.pick_import(ImportKind::Ffmpeg,cx))))
                .child(theme::button("import-native-codec","导入原生解码器",p,false).py_2().text_sm().on_click(cx.listener(|this,_,_,cx|this.pick_import(ImportKind::Native,cx))))
                .child(theme::button("import-local-audio","导入本地音乐",p,false).py_2().text_sm().on_click(cx.listener(|this,_,_,cx|this.pick_import(ImportKind::Audio,cx)))))
            .child(caption("外部程序和动态库会执行本机代码，请只选择可信来源。原生插件进程隔离不是权限沙箱。",p))
            .when(settings.ffmpeg.is_some(),|d|{
                let Some(bundle)=&settings.ffmpeg else{return d};
                let capabilities=bundle.codecs.join(", ");
                d.child(theme::raised(p).p_3().flex().flex_col().gap_2().child(div().child(bundle.version.clone()))
                    .child(caption(format!("已检测 {} 个音频解码器；需要保留完整 ffmpeg/ffprobe 文件夹。",bundle.codecs.len()),p))
                    .child(div().flex().gap_3()
                        .child(theme::button("use-ffmpeg","使用 FFmpeg",p,settings.choice==DecoderChoice::Ffmpeg).py_2().text_xs().on_click(cx.listener(|this,_,_,cx|this.choose_decoder(DecoderChoice::Ffmpeg,cx))))
                        .child(theme::button("copy-codec-capabilities","复制全部能力",p,false).py_2().text_xs().on_click(cx.listener(move |this,_,_,cx|{cx.write_to_clipboard(ClipboardItem::new_string(capabilities.clone()));this.notify("已复制当前 FFmpeg 的完整音频解码器列表",false,cx);})))
                        .child(theme::button("remove-ffmpeg","移除配置",p,false).py_2().text_xs().on_click(cx.listener(|this,_,_,cx|{this.prefs.decoders.ffmpeg=None;if this.prefs.decoders.choice==DecoderChoice::Ffmpeg {this.prefs.decoders.choice=DecoderChoice::Auto;}this.apply_decoder_settings();this.save(cx);cx.notify();})))))
            })
            .children(settings.native.iter().enumerate().map(|(index,provider)|{
                let id=provider.id.clone();let remove=id.clone();
                theme::raised(p).p_3().flex().flex_col().gap_2().child(div().child(provider.name.clone()))
                    .child(caption(format!("{} · {}",provider.id,if provider.extensions.is_empty(){"按音频内容探测".into()}else{provider.extensions.join(", ")}),p))
                    .child(div().flex().gap_3()
                        .child(theme::button(("use-native-codec",index),"使用此解码器",p,settings.choice==DecoderChoice::Native(id.clone())).py_2().text_xs().on_click(cx.listener(move |this,_,_,cx|this.choose_decoder(DecoderChoice::Native(id.clone()),cx))))
                        .child(theme::button(("remove-native-codec",index),"移除配置",p,false).py_2().text_xs().on_click(cx.listener(move |this,_,_,cx|{this.prefs.decoders.native.retain(|p|p.id!=remove);if this.prefs.decoders.choice==DecoderChoice::Native(remove.clone()){this.prefs.decoders.choice=DecoderChoice::Auto;}this.apply_decoder_settings();this.save(cx);cx.notify();}))))
            }))
            .child(caption("FFmpeg 需同时含 ffmpeg 和 ffprobe；DLL/dylib 必须符合 MewZich Decoder ABI v1，任意第三方 DLL 不能直接使用。外部解码的在线曲目先缓冲到磁盘。",p))
    }
}
