use crate::{
    engine::{self, Engine, Request},
    hub, voice,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    thread,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Icon, WindowBuilder},
};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

#[cfg(windows)]
pub const BROWSER_ARGS: &str = "--disable-features=Translate,msSmartScreenProtection,OptimizationHints --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-first-run --no-pings --proxy-server=http://127.0.0.1:9";
enum Action {
    Input(Value),
    Output(Value),
    Import(Vec<PathBuf>),
}
type Proxy = EventLoopProxy<Action>;
fn output(proxy: &Proxy, v: Value) {
    let _ = proxy.send_event(Action::Output(v));
}
fn notice(proxy: &Proxy, message: impl ToString) {
    output(proxy, json!({"type":"notice","text":message.to_string()}));
}
fn memory() -> Value {
    let (total, available) = crate::sys::memory();
    json!({"type":"memory","total":total,"available":available})
}
fn describe(path: &Path) -> Option<Value> {
    if !path.extension()?.eq_ignore_ascii_case("gguf") || !path.is_file() {
        return None;
    }
    let header = crate::gguf::inspect(path)?;
    let vision = !header.projector && crate::gguf::projector_for(path).is_some();
    Some(
        json!({"path":path,"name":path.file_stem()?.to_string_lossy(),"size":path.metadata().ok()?.len(),"context":header.context,
            "adapter":header.adapter,"projector":header.projector,"vision":vision}),
    )
}
const IMAGE_LIMIT: u64 = 30 * 1024 * 1024;
fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&e.to_ascii_lowercase().as_str()))
}
/// Read an image as a data URL; the UI resizes it before sending it to the model.
fn read_image(path: &Path) -> Result<Value, String> {
    use base64::Engine as _;
    if path.metadata().map_err(|e| e.to_string())?.len() > IMAGE_LIMIT {
        return Err("Choose an image smaller than 30 MB.".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let ext = path.extension().unwrap().to_string_lossy().to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "jpeg",
        other => other,
    };
    Ok(json!({"type":"attachImage","name":path.file_name().unwrap().to_string_lossy(),
        "data":format!("data:image/{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))}))
}
fn scan(dir: &Path, extra: &[PathBuf]) -> Vec<Value> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir.join("models"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    paths.sort();
    for item in extra {
        if !paths.contains(item) {
            paths.push(item.clone());
        }
    }
    paths.iter().filter_map(|p| describe(p)).collect()
}
fn save(path: &Path, value: &Value) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, path)
}
const ATTACH_LIMIT: u64 = 1024 * 1024;
const OFFLINE: &str = "Offline mode is on. Turn on model downloads in Settings > Privacy to use the internet.";
fn read_text(path: &Path) -> Result<Value, String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .and_then(|file| file.take(ATTACH_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > ATTACH_LIMIT {
        return Err("Choose a text file smaller than 1 MB.".into());
    }
    if bytes.contains(&0) {
        return Err("This looks like a binary file. Attach text or source code.".into());
    }
    let content = String::from_utf8(bytes).map_err(|_| "Choose a UTF-8 text file.")?;
    Ok(
        json!({"type":"attach","name":path.file_name().unwrap().to_string_lossy(),"content":content}),
    )
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut dir = env::current_exe()?.parent().unwrap().to_owned();
    if !dir.join("runtime").exists() && dir.ends_with("target/release") {
        dir = dir.parent().unwrap().parent().unwrap().join("Mote");
    }
    let data = crate::sys::data_dir().ok_or("Could not find a folder for Mote's data")?;
    fs::create_dir_all(&data)?;
    #[cfg(target_os = "macos")]
    if dir.ends_with("Contents/MacOS") {
        dir = crate::sys::mac_home(&dir.parent().unwrap().join("Resources"))?;
    }
    let history = data.join("workspace.json");
    let index = data.join("library.json");
    let mut extra: Vec<PathBuf> = fs::read(&index)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    let mut models = scan(&dir, &extra);
    let mut engine = Engine::default();
    let mut download = hub::Download::default();
    let mut voice = voice::Voice::default();
    let saved: Value = fs::read(&history).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default();
    // Internet access stays off unless the user turns on model downloads.
    let mut online = saved["settings"]["online"] == true;
    let background: (u8, u8, u8, u8) = if saved["settings"]["theme"] == "light" { (250, 250, 250, 255) } else { (25, 25, 27, 255) };
    let events = EventLoopBuilder::<Action>::with_user_event().build();
    let proxy = events.create_proxy();
    let ipc = proxy.clone();
    let drag = proxy.clone();
    let icon = Icon::from_rgba(include_bytes!("../ui/mote.rgba").to_vec(), 128, 128)?;
    let (w, h) = events
        .primary_monitor()
        .map(|m| {
            let s = m.size().to_logical::<f64>(m.scale_factor());
            ((s.width * 0.89).min(1260.), (s.height * 0.86).min(880.))
        })
        .unwrap_or((1120., 780.));
    let builder = WindowBuilder::new().with_title("Mote").with_decorations(false).with_background_color(background);
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true)
    };
    let window = builder
        .with_window_icon(Some(icon))
        .with_inner_size(LogicalSize::new(w, h))
        .with_min_inner_size(LogicalSize::new(680., 510.))
        .build(&events)?;
    if let Some(m) = window.current_monitor() {
        let s = m.size();
        let a = window.outer_size();
        let p = m.position();
        window.set_outer_position(tao::dpi::PhysicalPosition::new(
            p.x + s.width.saturating_sub(a.width) as i32 / 2,
            p.y + s.height.saturating_sub(a.height) as i32 / 2,
        ));
    }
    let mut context = WebContext::new(Some(data.join("WebView")));
    let html = include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*PANELS*/", include_str!("../ui/panels.css"))
        .replace("/*FEATURES*/", include_str!("../ui/features.css"))
        .replace("/*MARKDOWN*/", include_str!("../ui/markdown.js"))
        .replace("/*VOICE*/", include_str!("../ui/voice.js"))
        .replace("/*PAGES*/", include_str!("../ui/pages.js"))
        .replace("/*MENU*/", include_str!("../ui/menu.js"))
        .replace("/*CATALOG*/", include_str!("../ui/catalog.js"))
        .replace("/*PACKS*/", include_str!("../ui/packs.js"))
        .replace("/*STUDIO*/", include_str!("../ui/studio.js"))
        .replace("/*TRAIN*/", include_str!("../ui/train.js"))
        .replace("/*VISION*/", include_str!("../ui/vision.js"))
        .replace("/*SPEECH*/", include_str!("../ui/speech.js"))
        .replace("/*LEGAL*/", include_str!("../ui/legal.js"))
        .replace("/*LEGALDATA*/", &format!("const LEGAL={};", json!({"privacy":include_str!("../PRIVACY.md"),"terms":include_str!("../TERMS.md"),"notices":include_str!("../THIRD_PARTY_NOTICES.md")})))
        .replace("/*URBANIST*/", include_str!("../ui/vendor/urbanist.css"))
        .replace("/*SCRIPT*/", include_str!("../ui/app.js"));
    // WebView2 may report the initial NavigateToString as a data URI.
    // Allow the single embedded document and refuse subsequent navigation.
    let first_document = std::cell::Cell::new(true);
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(true).with_devtools(false).with_hotkeys_zoom(false).with_background_color(background);
    // The UI never needs the network (IPC and inline HTML only). On Windows a dead proxy
    // also stops WebView2's own background requests (experiments, reputation checks, telemetry).
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_browser_accelerator_keys(false).with_default_context_menus(false).with_additional_browser_args(BROWSER_ARGS)
    };
    let builder = builder
        .with_navigation_handler(move |_|first_document.replace(false))
        .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
        .with_drag_drop_handler(move|e|{
            if let DragDropEvent::Drop{paths,..}=e{let _=drag.send_event(Action::Import(paths));}
            true
        })
        .with_ipc_handler(move|r|{
            if let Ok(v)=serde_json::from_str(r.body()){let _=ipc.send_event(Action::Input(v));}
        }).with_html(html);
    #[cfg(not(target_os = "linux"))]
    let web = builder.build(&window)?;
    // macOS routes Cmd+C/V/X/A/Z and Cmd+Q through the menu bar, so Mote needs one.
    #[cfg(target_os = "macos")]
    let _menu = {
        use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu, accelerator::{Accelerator, Code, Modifiers}};
        let quit = MenuItem::new("Quit Mote", true, Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyQ)));
        let quit_id = quit.id().clone();
        let menu = Menu::new();
        let app = Submenu::with_items("Mote", true, &[&PredefinedMenuItem::hide(None), &PredefinedMenuItem::hide_others(None), &PredefinedMenuItem::separator(), &quit])?;
        let edit = Submenu::with_items("Edit", true, &[
            &PredefinedMenuItem::undo(None), &PredefinedMenuItem::redo(None), &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None), &PredefinedMenuItem::copy(None), &PredefinedMenuItem::paste(None), &PredefinedMenuItem::select_all(None),
        ])?;
        let win = Submenu::with_items("Window", true, &[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::fullscreen(None)])?;
        menu.append_items(&[&app, &edit, &win])?;
        menu.init_for_nsapp();
        let p = std::sync::Mutex::new(proxy.clone());
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == quit_id {
                let _ = p.lock().unwrap().send_event(Action::Input(json!({"cmd":"close"})));
            }
        }));
        menu
    };
    #[cfg(target_os = "linux")]
    let web = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("No GTK container for the window")?)?
    };
    let mut active = None;
    let images_dir = data.join("images");
    let audio_dir = data.join("audio");
    let image_job = crate::media::Job::default();
    let voice_job = crate::media::Job::default();
    let datasets_dir = data.join("datasets");
    let trainer = crate::train::Trainer::default();
    let yolo = crate::vision::Worker::default();
    let drafts = crate::speech::Drafts::default();
    let cuda = crate::gpu::Installer::default();
    let vision_data = data.clone();
    let vision = move || crate::vision::Vision::new(&vision_data);
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep_context = &context;
        match event {
            Event::WindowEvent { window_id, .. } if window_id != window.id() => {}
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                trainer.cancel();
                yolo.cancel();
                engine.unload();
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                output(&proxy, json!({"type":"window","max":window.is_maximized()}));
            }
            Event::UserEvent(Action::Output(v)) => {
                if v["type"] == "voiceEnd" || v["type"] == "spRecorded" {
                    voice.finish();
                }
                if v["type"] == "spTrainDone" && v["path"].is_string() {
                    output(&proxy, json!({"type":"whisperModels","models":voice::models(&dir)}));
                }
                if v["type"] == "trainDone" && v["path"].is_string() {
                    models = scan(&dir, &extra);
                    output(&proxy, json!({"type":"models","models":models}));
                }
                if v["type"] == "downloadEnd" {
                    download.finish();
                    models = scan(&dir, &extra);
                    output(&proxy, json!({"type":"models","models":models}));
                }
                if let Some(id) = v["id"].as_u64() {
                    if active != Some(id) {
                        return;
                    }
                    if v["type"] == "done" || v["type"] == "error" {
                        active = None;
                    }
                    if v["type"] == "error" {
                        engine.unload();
                    }
                }
                let _ = web.evaluate_script(&format!("window.receive({v})"));
            }
            Event::UserEvent(Action::Import(paths)) => {
                let mut selected = None;
                for p in paths {
                    if p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
                    {
                        let Some(model) = describe(&p) else {
                            notice(&proxy, "This is not a readable GGUF model.");
                            continue;
                        };
                        if model["adapter"] == true {
                            notice(&proxy, crate::gguf::ADAPTER_NOTICE);
                            continue;
                        }
                        if model["projector"] == true {
                            notice(&proxy, "This is a vision projector (mmproj). Put it in the same folder as its chat model, and that model can see images.");
                            continue;
                        }
                        if !extra.contains(&p) && !p.starts_with(dir.join("models")) {
                            extra.push(p.clone());
                        }
                        selected = Some(p);
                    } else if is_image(&p) {
                        match read_image(&p) {
                            Ok(v) => output(&proxy, v),
                            Err(e) => notice(&proxy, e),
                        }
                    } else {
                        match read_text(&p) {
                            Ok(v) => output(&proxy, v),
                            Err(e) => notice(&proxy, e),
                        }
                    }
                }
                if let Some(p) = selected {
                    if let Err(e) = save(&index, &json!(extra)) {
                        notice(&proxy, e)
                    }
                    models = scan(&dir, &extra);
                    output(
                        &proxy,
                        json!({"type":"models","models":models,"selected":p}),
                    );
                }
            }
            Event::UserEvent(Action::Input(v)) => match v["cmd"].as_str().unwrap_or_default() {
                "init" => {
                    let state: Value = fs::read(&history)
                        .ok()
                        .and_then(|s| serde_json::from_slice(&s).ok())
                        .unwrap_or_default();
                    let cores = thread::available_parallelism().map_or(2, usize::from);
                    output(
                        &proxy,
                        json!({"type":"init","models":models,"state":state,"cores":cores,
                            "whisper":voice::models(&dir),"version":env!("CARGO_PKG_VERSION"),
                            "home":crate::sys::home(),"os":std::env::consts::OS,"smoke":env::var_os("MOTE_SMOKE").is_some(),
                        "packs":crate::media::packs(&dir)}),
                    );
                    output(&proxy, memory());
                    let (p, d) = (proxy.clone(), dir.clone());
                    thread::spawn(move || {
                        output(&p, json!({"type":"devices","devices":engine::devices(&d)}))
                    });
                }
                "preload" if active.is_none() => {
                    let p = proxy.clone();
                    let result = serde_json::from_value::<engine::Config>(v["config"].clone())
                        .map_err(|e| e.to_string())
                        .and_then(|config| {
                            if !models.iter().any(|m| m["path"] == json!(config.model)) {
                                return Err("Select a local model.".into());
                            }
                            engine.preload(&dir, config, move |v| output(&p, v))
                        });
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"preloadError","error":e}));
                    }
                }
                "network" => {
                    online = v["allow"] == true;
                    if !online {
                        download.pause();
                    }
                }
                "voice" => {
                    let p = proxy.clone();
                    let whisper = voice::models(&dir);
                    let model = v["model"]
                        .as_str()
                        .and_then(|m| whisper.iter().find(|w| w["path"] == m))
                        .or(whisper.first())
                        .and_then(|w| w["path"].as_str())
                        .map(PathBuf::from)
                        .unwrap_or_else(|| dir.join("models/whisper/ggml-base-q5_1.bin"));
                    let language: String = v["language"]
                        .as_str()
                        .filter(|l| l.len() <= 5 && l.bytes().all(|b| b.is_ascii_lowercase()))
                        .unwrap_or("en")
                        .into();
                    let options = voice::Options {
                        model,
                        language,
                        threads: thread::available_parallelism().map_or(4, usize::from).min(8),
                        silence_ms: v["silence"].as_u64().unwrap_or(1300).clamp(500, 5000),
                        ..Default::default()
                    };
                    if let Err(e) = voice.start(dir.clone(), data.clone(), options, move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"voiceEnd","error":e}));
                    }
                }
                "packs" => output(&proxy, json!({"type":"packs","packs":crate::media::packs(&dir)})),
                "gallery" => {
                    let (p, d) = (proxy.clone(), images_dir.clone());
                    thread::spawn(move || output(&p, json!({"type":"gallery","items":crate::media::gallery(&d)})));
                }
                "image" => {
                    if image_job.busy() {
                        return;
                    }
                    let p = proxy.clone();
                    let gpu = v["gpu"] != false;
                    crate::media::generate_image(dir.clone(), images_dir.clone(), v["request"].clone(), image_job.clone(), gpu, move |v| output(&p, v));
                }
                "imageCancel" => image_job.cancel(),
                "speak" => {
                    if voice_job.busy() {
                        return;
                    }
                    let p = proxy.clone();
                    crate::media::speak(dir.clone(), audio_dir.clone(), v["request"].clone(), voice_job.clone(), move |v| output(&p, v));
                }
                "saveMedia" => {
                    let src = v["path"].as_str().map(PathBuf::from).filter(|s| s.starts_with(&images_dir) || s.starts_with(&audio_dir));
                    if let Some(src) = src.filter(|s| s.is_file()) {
                        let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                        if let Some(to) = rfd::FileDialog::new().set_parent(&window).set_file_name(src.file_name().unwrap().to_string_lossy()).add_filter(&ext, &[&ext]).save_file() {
                            match fs::copy(&src, &to) {
                                Ok(_) => notice(&proxy, "Saved"),
                                Err(e) => notice(&proxy, format!("Could not save. {e}")),
                            }
                        }
                    }
                }
                "revealMedia" => {
                    let folder = if v["kind"] == "audio" { audio_dir.clone() } else { images_dir.clone() };
                    let _ = fs::create_dir_all(&folder);
                    crate::sys::reveal(&folder);
                }
                // Self-test for CI and new platforms: the UI reports back, then Mote quits.
                "smoke" => {
                    println!("MOTE_SMOKE {v}");
                    engine.unload();
                    *flow = ControlFlow::Exit;
                }
                "katex" => {
                    let css = serde_json::to_string(include_str!("../ui/vendor/katex.css")).unwrap();
                    let script = format!("(()=>{{const s=document.createElement('style');s.textContent={css};document.head.append(s)}})();{};window.katexReady&&katexReady()", include_str!("../ui/vendor/katex.min.js"));
                    let _ = web.evaluate_script(&script);
                }
                "dsList" => output(&proxy, json!({"type":"datasets","items":crate::train::list(&datasets_dir)})),
                "dsLoad" => {
                    let id = v["id"].as_str().unwrap_or_default();
                    output(&proxy, json!({"type":"dataset","id":id,"data":crate::train::load(&datasets_dir, id)}));
                }
                "dsSave" => {
                    if let Err(e) = crate::train::save(&datasets_dir, v["id"].as_str().unwrap_or_default(), &v["data"]) {
                        notice(&proxy, format!("Could not save the dataset. {e}"));
                    }
                }
                "dsRemove" => {
                    crate::train::remove(&datasets_dir, v["id"].as_str().unwrap_or_default());
                    output(&proxy, json!({"type":"datasets","items":crate::train::list(&datasets_dir)}));
                }
                "dsImport" => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_parent(&window)
                        .add_filter("Datasets", &["jsonl", "json", "csv", "tsv", "txt", "md"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        match crate::train::read_import(&path) {
                            Ok(text) => output(&proxy, json!({"type":"dsFile","name":path.file_stem().map(|s| s.to_string_lossy()),"ext":path.extension().map(|s| s.to_string_lossy().to_lowercase()),"text":text})),
                            Err(e) => notice(&proxy, e),
                        }
                    }
                }
                "train" => {
                    let model = PathBuf::from(v["model"].as_str().unwrap_or_default());
                    if !models.iter().any(|m| m["path"] == json!(model)) {
                        output(&proxy, json!({"type":"trainDone","error":"Pick a local model to train."}));
                        return;
                    }
                    let rows = v["rows"].as_array().into_iter().flatten().filter_map(|r| {
                        let s = |i: usize| r[i].as_str().unwrap_or_default().to_owned();
                        (!s(1).trim().is_empty() && !s(2).trim().is_empty()).then(|| (s(0), s(1), s(2)))
                    }).collect();
                    let job = crate::train::Job {
                        model,
                        rows,
                        epochs: v["epochs"].as_u64().unwrap_or(2).clamp(1, 50) as u32,
                        lr: v["lr"].as_f64().unwrap_or(1e-5).clamp(1e-7, 1e-2) as f32,
                        context: v["context"].as_u64().unwrap_or(512).clamp(64, 4096) as u32,
                        name: v["name"].as_str().unwrap_or("trained").to_owned(),
                    };
                    let p = proxy.clone();
                    if let Err(e) = trainer.start(dir.join("runtime"), dir.join("models"), data.join("training"), job, move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"trainDone","error":e}));
                    }
                }
                "trainCancel" => trainer.cancel(),
                "vStatus" => {
                    let v = vision();
                    output(&proxy, json!({"type":"vStatus","ready":v.ready(),"busy":yolo.busy(),"sets":v.list(),"models":v.trained()}));
                }
                "vSetup" if !online => output(&proxy, json!({"type":"vSetupDone","error":OFFLINE})),
                "vSetup" => {
                    let p = proxy.clone();
                    if let Err(e) = yolo.setup(vision(), move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"vSetupDone","error":e}));
                    }
                }
                "vLoad" => {
                    let id = v["id"].as_str().unwrap_or_default().to_owned();
                    let (p, root) = (proxy.clone(), data.clone());
                    thread::spawn(move || output(&p, json!({"type":"vSet","id":id,"data":crate::vision::Vision::new(&root).load(&id)})));
                }
                "vSave" => {
                    if let Err(e) = vision().save(v["id"].as_str().unwrap_or_default(), &v["data"]) {
                        notice(&proxy, format!("Could not save the dataset. {e}"));
                    }
                }
                "vRemove" => {
                    vision().remove(v["id"].as_str().unwrap_or_default());
                    let v = vision();
                    output(&proxy, json!({"type":"vStatus","ready":v.ready(),"busy":yolo.busy(),"sets":v.list(),"models":v.trained()}));
                }
                "vAdd" => {
                    let s = |k: &str| v[k].as_str().unwrap_or_default();
                    let r = vision().add_image(s("id"), s("file"), s("data"), s("thumb"));
                    output(&proxy, json!({"type":"vAdded","id":s("id"),"file":s("file"),"error":r.err()}));
                }
                "vRemoveImage" => vision().remove_image(v["id"].as_str().unwrap_or_default(), v["file"].as_str().unwrap_or_default()),
                "vImage" => {
                    let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
                    let (p, root, id, file) = (proxy.clone(), data.clone(), s("id"), s("file"));
                    thread::spawn(move || output(&p, json!({"type":"vImage","id":id,"file":file,"data":crate::vision::Vision::new(&root).image(&id, &file)})));
                }
                "vPredict" => {
                    let vi = vision();
                    let id = v["id"].as_str().unwrap_or_default();
                    let images: Vec<PathBuf> = v["files"].as_array().into_iter().flatten().filter_map(|f| vi.image_path(id, f.as_str()?)).take(5000).collect();
                    let p = proxy.clone();
                    let result = vi.model_path(v["model"].as_str().unwrap_or_default()).ok_or_else(|| "Pick a YOLO model.".to_string())
                        .and_then(|m| yolo.predict(vi, m, images, v["conf"].as_f64().unwrap_or(0.35).clamp(0.05, 0.95), move |v| output(&p, v)));
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"vPredictDone","error":e}));
                    }
                }
                "vTrain" => {
                    let vi = vision();
                    let p = proxy.clone();
                    let result = vi.model_path(v["base"].as_str().unwrap_or("yolov8n")).ok_or_else(|| "The base model is missing. Run YOLO setup again.".to_string()).and_then(|base| {
                        yolo.train(vi, v["id"].as_str().unwrap_or_default().to_owned(), base, v["epochs"].as_u64().unwrap_or(30).clamp(1, 300) as u32,
                            v["imgsz"].as_u64().unwrap_or(640).clamp(160, 1280) as u32 / 32 * 32, v["name"].as_str().unwrap_or("yolo-model").to_owned(), move |v| output(&p, v))
                    });
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"vTrainDone","error":e}));
                    }
                }
                "vExport" => {
                    let vi = vision();
                    let p = proxy.clone();
                    let result = vi.model_path(v["name"].as_str().unwrap_or_default()).ok_or_else(|| "Model not found.".to_string())
                        .and_then(|m| yolo.export(vi, m, v["format"].as_str().unwrap_or("onnx").to_owned(), move |v| output(&p, v)));
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"vExportDone","error":e}));
                    }
                }
                "vSaveAs" => {
                    let root = vision().models();
                    let src = v["path"].as_str().map(PathBuf::from).filter(|s| s.starts_with(&root) && s.is_file());
                    if let Some(src) = src {
                        let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                        if let Some(to) = rfd::FileDialog::new().set_parent(&window).set_file_name(src.file_name().unwrap().to_string_lossy()).add_filter(&ext, &[&ext]).save_file() {
                            match fs::copy(&src, &to) {
                                Ok(_) => notice(&proxy, format!("Saved {}", to.display())),
                                Err(e) => notice(&proxy, format!("Could not save. {e}")),
                            }
                        }
                    }
                }
                "vModelRemove" => {
                    vision().remove_model(v["name"].as_str().unwrap_or_default());
                    let v = vision();
                    output(&proxy, json!({"type":"vStatus","ready":v.ready(),"busy":yolo.busy(),"sets":v.list(),"models":v.trained()}));
                }
                "vCancel" => yolo.cancel(),
                "spStatus" => {
                    let sp = crate::speech::Speech::new(&data);
                    let bases: Vec<Value> = crate::speech::BASES.iter().map(|b| json!({"size":b.0,"label":b.2,"ready":sp.base_ready(b.0)})).collect();
                    output(&proxy, json!({"type":"spStatus","ready":yolo.speech_ready(&vision()),"bases":bases,"sets":sp.list(),"busy":yolo.busy()}));
                }
                "spSetup" if !online => output(&proxy, json!({"type":"spSetupDone","error":OFFLINE})),
                "spSetup" => {
                    let p = proxy.clone();
                    let size = v["size"].as_str().unwrap_or("tiny").to_owned();
                    if let Err(e) = yolo.speech_setup(vision(), crate::speech::Speech::new(&data), size, move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"spSetupDone","error":e}));
                    }
                }
                "spLoad" => {
                    let id = v["id"].as_str().unwrap_or_default();
                    output(&proxy, json!({"type":"spSet","id":id,"data":crate::speech::Speech::new(&data).load(id)}));
                }
                "spSave" => {
                    if let Err(e) = crate::speech::Speech::new(&data).save(v["id"].as_str().unwrap_or_default(), &v["data"]) {
                        notice(&proxy, format!("Could not save the dataset. {e}"));
                    }
                }
                "spRemove" => {
                    let sp = crate::speech::Speech::new(&data);
                    sp.remove(v["id"].as_str().unwrap_or_default());
                    output(&proxy, json!({"type":"spSets","sets":sp.list()}));
                }
                "spAdd" => {
                    let s = |k: &str| v[k].as_str().unwrap_or_default();
                    let r = crate::speech::Speech::new(&data).add_clip(s("id"), s("file"), s("data"));
                    if let Err(e) = r {
                        notice(&proxy, e);
                    }
                }
                "spRemoveClip" => crate::speech::Speech::new(&data).remove_clip(v["id"].as_str().unwrap_or_default(), v["file"].as_str().unwrap_or_default()),
                "spAudio" => {
                    let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
                    let (p, root, id, file) = (proxy.clone(), data.clone(), s("id"), s("file"));
                    thread::spawn(move || output(&p, json!({"type":"spAudio","file":file,"data":crate::speech::Speech::new(&root).clip_url(&id, &file)})));
                }
                "spDraft" => {
                    let sp = crate::speech::Speech::new(&data);
                    let id = v["id"].as_str().unwrap_or_default();
                    let clips: Vec<(String, PathBuf)> = v["files"].as_array().into_iter().flatten().filter_map(|f| {
                        let f = f.as_str()?;
                        Some((f.to_owned(), sp.clip_path(id, f).filter(|p| p.is_file())?))
                    }).collect();
                    let whisper = voice::models(&dir);
                    let model = v["model"].as_str().and_then(|m| whisper.iter().find(|w| w["path"] == m)).or(whisper.last()).and_then(|w| w["path"].as_str()).map(PathBuf::from).unwrap_or_default();
                    let options = voice::Options { model, language: v["lang"].as_str().filter(|l| l.len() <= 5).unwrap_or("en").to_owned(), threads: thread::available_parallelism().map_or(4, usize::from).min(8), ..Default::default() };
                    let p = proxy.clone();
                    if let Err(e) = drafts.start(dir.clone(), clips, options, move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"spDraftDone","error":e}));
                    }
                }
                "spDraftCancel" => drafts.cancel(),
                "spRecord" => {
                    let sp = crate::speech::Speech::new(&data);
                    let (id, file) = (v["id"].as_str().unwrap_or_default().to_owned(), v["file"].as_str().unwrap_or_default().to_owned());
                    let Some(keep) = sp.clip_path(&id, &file) else { return };
                    let _ = fs::create_dir_all(keep.parent().unwrap());
                    let whisper = voice::models(&dir);
                    let model = whisper.last().and_then(|w| w["path"].as_str()).map(PathBuf::from).unwrap_or_default();
                    let options = voice::Options { model, language: v["lang"].as_str().filter(|l| l.len() <= 5).unwrap_or("en").to_owned(), threads: thread::available_parallelism().map_or(4, usize::from).min(8), silence_ms: 2500, keep: Some(keep), max_seconds: 29 };
                    let p = proxy.clone();
                    let result = voice.start(dir.clone(), data.clone(), options, move |mut v| {
                        let t = match v["type"].as_str() { Some("voiceEnd") => "spRecorded", Some("voiceLevel") => "spLevel", Some("voiceState") => "spState", _ => "spOther" };
                        v["type"] = json!(t);
                        v["file"] = json!(file);
                        output(&p, v)
                    });
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"spRecorded","error":e}));
                    }
                }
                "spTrain" => {
                    let sp = crate::speech::Speech::new(&data);
                    let id = v["id"].as_str().unwrap_or_default();
                    let size = v["size"].as_str().unwrap_or("tiny");
                    let meta = sp.load(id).unwrap_or_default();
                    let clips: Vec<Value> = meta["clips"].as_array().into_iter().flatten().filter_map(|c| {
                        let text = c["text"].as_str().filter(|t| !t.trim().is_empty())?;
                        let path = sp.clip_path(id, c["file"].as_str()?).filter(|p| p.is_file())?;
                        Some(json!({"wav":path,"text":text}))
                    }).collect();
                    let name = crate::vision::clean_name(v["name"].as_str().unwrap_or("my-voice"));
                    let mut out = dir.join("models/whisper").join(format!("ggml-{name}.bin"));
                    let mut n = 2;
                    while out.exists() {
                        out = dir.join("models/whisper").join(format!("ggml-{name}-{n}.bin"));
                        n += 1;
                    }
                    let p = proxy.clone();
                    let result = if clips.len() < 4 {
                        Err("Transcribe at least 4 clips first. An hour of speech gives clear gains.".to_string())
                    } else if !sp.base_ready(size) {
                        Err("Download the Whisper base model first.".to_string())
                    } else {
                        yolo.speech_train(vision(), sp.base_dir(size), meta["lang"].as_str().unwrap_or("en").to_owned(), clips, v["epochs"].as_u64().unwrap_or(5).clamp(1, 50) as u32,
                            v["lr"].as_f64().unwrap_or(1e-5).clamp(1e-7, 1e-3), v["freeze"] == true, out, move |v| output(&p, v))
                    };
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"spTrainDone","error":e}));
                    }
                }
                "gpuInfo" => {
                    let (p, d) = (proxy.clone(), dir.clone());
                    thread::spawn(move || output(&p, crate::gpu::status(&d)));
                }
                "cudaInstall" if !online => output(&proxy, json!({"type":"cudaDone","error":OFFLINE})),
                "cudaInstall" => {
                    let p = proxy.clone();
                    if let Err(e) = cuda.start(dir.clone(), move |v| output(&p, v)) {
                        output(&proxy, json!({"type":"cudaDone","error":e}));
                    }
                }
                "whisperList" => output(&proxy, json!({"type":"whisperModels","models":voice::models(&dir)})),
                "voiceStop" => voice.stop(),
                "voiceCancel" => voice.cancel(),
                "export" => {
                    let name = v["name"]
                        .as_str()
                        .unwrap_or("chat")
                        .chars()
                        .map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' })
                        .take(60)
                        .collect::<String>();
                    let ext = v["ext"]
                        .as_str()
                        .filter(|e| e.len() <= 12 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
                        .unwrap_or("md");
                    let file = if ext == "Dockerfile" { ext.to_owned() } else { format!("{}.{ext}", name.trim()) };
                    if let Some(path) = rfd::FileDialog::new()
                        .set_parent(&window)
                        .set_file_name(file)
                        .add_filter(if ext == "md" { "Markdown" } else { "File" }, &[ext])
                        .add_filter("All files", &["*"])
                        .save_file()
                    {
                        match fs::write(&path, v["text"].as_str().unwrap_or_default()) {
                            Ok(()) => notice(&proxy, if ext == "md" { "Chat exported" } else { "File saved" }),
                            Err(e) => notice(&proxy, format!("Could not export. {e}")),
                        }
                    }
                }
                "memory" => output(&proxy, memory()),
                "catalog" | "files" if !online => {
                    output(&proxy, json!({"type":"hub","seq":v["seq"],"error":OFFLINE}));
                }
                "download" if !online => {
                    output(&proxy, json!({"type":"downloadEnd","error":OFFLINE}));
                }
                "catalog" | "files" => {
                    let p = proxy.clone();
                    let query = v["query"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(180)
                        .collect::<String>();
                    thread::spawn(move || {
                        let response = if v["cmd"] == "catalog" {
                            hub::search(&query).map(|s| json!(s))
                        } else {
                            hub::files(&query).map(|s| json!(s))
                        };
                        let result = match response {
                            Ok(rows) => json!({"type":"hub","seq":v["seq"],"rows":rows}),
                            Err(e) => json!({"type":"hub","seq":v["seq"],"error":e}),
                        };
                        output(&p, result);
                    });
                }
                "download" => {
                    let p = proxy.clone();
                    let lanes = v["lanes"].as_u64().unwrap_or(4) as usize;
                    let result = serde_json::from_value(v["model"].clone())
                        .map_err(|e| e.to_string())
                        .and_then(|file| {
                            download.start(dir.join("models"), file, lanes, move |v| output(&p, v))
                        });
                    if let Err(e) = result {
                        notice(&proxy, e);
                    }
                }
                "pause" => download.pause(),
                "save" => {
                    if let Err(e) = save(&history, &v["state"]) {
                        notice(&proxy, format!("Could not save chats. {e}"))
                    }
                }
                "open" | "attach" => {
                    let models = v["cmd"] == "open";
                    let dialog = rfd::FileDialog::new().set_parent(&window);
                    if models {
                        if let Some(files) =
                            dialog.add_filter("GGUF models", &["gguf"]).pick_files()
                        {
                            let _ = proxy.send_event(Action::Import(files));
                        }
                    } else if let Some(files) = dialog
                        .add_filter(
                            "Images, text and code",
                            &[
                                "png", "jpg", "jpeg", "webp", "gif", "bmp", "txt", "md", "csv", "json", "log", "rs", "py",
                                "js", "ts", "tsx", "jsx", "html", "css", "c", "h", "cpp", "hpp", "cs", "java", "kt", "go",
                                "rb", "php", "swift", "sql", "sh", "ps1", "bat", "toml", "yaml", "yml", "xml", "ini", "tex",
                            ],
                        )
                        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                        .add_filter(
                            "Text and code",
                            &[
                                "txt", "md", "csv", "json", "log", "rs", "py", "js", "ts", "tsx",
                                "jsx", "html", "css", "c", "h", "cpp", "hpp", "cs", "java", "kt",
                                "go", "rb", "php", "swift", "sql", "sh", "ps1", "bat", "toml",
                                "yaml", "yml", "xml", "ini", "tex",
                            ],
                        )
                        .add_filter("All files", &["*"])
                        .pick_files()
                    {
                        let _ = proxy.send_event(Action::Import(files));
                    }
                }
                "refresh" => {
                    models = scan(&dir, &extra);
                    output(&proxy, json!({"type":"models","models":models}));
                }
                "chat" => {
                    let id = v["id"].as_u64().unwrap_or(0);
                    if active.is_some() {
                        return;
                    }
                    active = Some(id);
                    let p = proxy.clone();
                    let result = serde_json::from_value::<Request>(v["request"].clone())
                        .map_err(|e| e.to_string())
                        .and_then(|request| {
                            if !models
                                .iter()
                                .any(|m| m["path"] == json!(request.config.model))
                            {
                                return Err("Select a local model.".into());
                            }
                            engine.start(&dir, request, move |mut v| {
                                v["id"] = json!(id);
                                output(&p, v)
                            })
                        });
                    if let Err(e) = result {
                        output(&proxy, json!({"type":"error","id":id,"error":e}));
                    }
                }
                "unload" => {
                    active = None;
                    engine.unload();
                    engine = Engine::default();
                }
                "minimize" => window.set_minimized(true),
                "maximize" => window.set_maximized(!window.is_maximized()),
                "drag" => {
                    let _ = window.drag_window();
                }
                "close" => {
                    trainer.cancel();
                    yolo.cancel();
                    voice.cancel();
                    image_job.cancel();
                    engine.unload();
                    *flow = ControlFlow::Exit;
                }
                _ => (),
            },
            _ => (),
        }
    })
}
