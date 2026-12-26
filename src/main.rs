#![windows_subsystem = "windows"]
use std::{collections::HashMap, env, fs, path::PathBuf};
use tao::{dpi::LogicalSize, event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy}, window::{Window, WindowBuilder}};
use wry::{dpi::{LogicalPosition, LogicalSize as Size}, Rect, WebContext, WebView, WebViewBuilder};

const BAR: f64 = 100.0;

// тёмная шторка поверх сайта: from и to задают прозрачность
const FADE: &str = "window.pf=(from,to,ms)=>{let d=document.getElementById('pf');if(!d){d=document.createElement('div');d.id='pf';document.documentElement.appendChild(d)}d.style.cssText='position:fixed;inset:0;background:#090b09;z-index:2147483647;pointer-events:none;opacity:'+to;d.animate([{opacity:from},{opacity:to}],ms)};addEventListener('DOMContentLoaded',()=>pf(1,0,400));";

fn rect(w: &Window, top: f64, height: Option<f64>) -> Rect {
    let (px, k) = (w.inner_size(), w.scale_factor());
    let (width, full) = (px.width as f64 / k, px.height as f64 / k);
    Rect {
        position: LogicalPosition::new(0.0, top).into(),
        size: Size::new(width, height.unwrap_or(full - top)).into(),
    }
}

// у каждого аккаунта своя папка с cookies, поэтому входы не смешиваются
fn account(w: &Window, dir: &PathBuf, id: &str, tx: &EventLoopProxy<String>) -> wry::Result<(WebContext, WebView)> {
    let mut ctx = WebContext::new(Some(dir.join(format!("acc-{id}"))));
    let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
    let k = id.to_string();
    let (i, j) = (id.to_string(), id.to_string());
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url("https://funpay.com/chat/")
        .with_bounds(rect(w, BAR, None))
        .with_visible(false)
        .with_initialization_script(FADE)
        .with_initialization_script(include_str!("bot.js"))
        // странице сайта разрешено только одно: прислать событие боту
        .with_ipc_handler(move |r| {
            if r.uri().to_string().starts_with("https://funpay.com/") {
                let _ = c.send_event(format!("evt|{k}|{}", r.body()));
            }
        })
        .with_document_title_changed_handler(move |t| { let _ = a.send_event(format!("title|{i}|{t}")); })
        .with_new_window_req_handler(move |u| {
            if u.starts_with("https://") { let _ = b.send_event(format!("open|{j}|{u}")); }
            false
        })
        .build_as_child(w)?;
    Ok((ctx, view))
}

fn main() -> wry::Result<()> {
    let dir = PathBuf::from(env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("Prilavok");
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("data.json");
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let tx = events.create_proxy();
    let window = WindowBuilder::new().with_title("Prilavok")
        .with_window_icon(tao::window::Icon::from_rgba(include_bytes!("../icon.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(LogicalSize::new(1200.0, 780.0)).build(&events).expect("window");
    let mut ui_ctx = WebContext::new(Some(dir.join("ui")));
    let ipc = tx.clone();
    let ui = WebViewBuilder::new_with_web_context(&mut ui_ctx)
        .with_html(include_str!("ui.html"))
        .with_bounds(rect(&window, 0.0, None))
        .with_ipc_handler(move |r| { let _ = ipc.send_event(r.body().clone()); })
        .build_as_child(&window)?;

    let mut pages: HashMap<String, (WebContext, WebView)> = HashMap::new();
    let mut cur = String::new();

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let _ = ui.set_bounds(rect(&window, 0.0, (!cur.is_empty()).then_some(BAR)));
                for p in pages.values() { let _ = p.1.set_bounds(rect(&window, BAR, None)); }
            }
            Event::UserEvent(msg) => {
                let m: Vec<&str> = msg.splitn(3, '|').collect();
                if m.len() < 3 { return; }
                let (cmd, id, arg) = (m[0], m[1], m[2]);
                if !id.chars().all(|c| c.is_ascii_digit()) { return; }
                if (cmd == "warm" || cmd == "open") && !id.is_empty() && !pages.contains_key(id) {
                    if let Ok(p) = account(&window, &dir, id, &tx) { pages.insert(id.to_string(), p); }
                }
                match cmd {
                    "ready" => {
                        let data = fs::read_to_string(&file).unwrap_or_else(|_| "null".into());
                        let _ = ui.evaluate_script(&format!("load({data})"));
                    }
                    "save" => {
                        // сначала во временный файл, чтобы сбой не испортил данные
                        let tmp = file.with_extension("tmp");
                        if fs::write(&tmp, arg).is_ok() { let _ = fs::rename(&tmp, &file); }
                    }
                    "evt" => { let _ = ui.evaluate_script(&format!("bot({id:?},{arg:?})")); }
                    "tick" => { if let Some(p) = pages.get(id) { let _ = p.1.evaluate_script("window.pbTick&&pbTick()"); } }
                    "raise" => { if let Some(p) = pages.get(id) { let _ = p.1.evaluate_script("window.pbRaise&&pbRaise()"); } }
                    "say" => { if let Some(p) = pages.get(id) { let _ = p.1.evaluate_script(&format!("window.pbSay&&pbSay({arg})")); } }
                    "do" => { if let Some(p) = pages.get(id) { let _ = p.1.evaluate_script(&format!("window.pbDo&&pbDo({arg})")); } }
                    "tg" => {
                        // токен, chat_id и текст идут тремя частями через перевод строки
                        let s = arg.to_string();
                        std::thread::spawn(move || {
                            let v: Vec<&str> = s.splitn(3, '\n').collect();
                            if v.len() == 3 {
                                let _ = ureq::post(&format!("https://api.telegram.org/bot{}/sendMessage", v[0]))
                                    .timeout(std::time::Duration::from_secs(10))
                                    .send_form(&[("chat_id", v[1]), ("text", v[2])]);
                            }
                        });
                    }
                    "title" => { let _ = ui.evaluate_script(&format!("title({id:?},{arg:?})")); }
                    "close" => {
                        // удалённый аккаунт должен выйти из FunPay, а не оставить cookies на диске
                        if let Some(p) = pages.get(id) {
                            let _ = p.1.clear_all_browsing_data();
                            let _ = p.1.load_url("about:blank");
                        }
                    }
                    "fade" => { if let Some(p) = pages.get(id) { let _ = p.1.evaluate_script("window.pf&&pf(0,1,250)"); } }
                    "back" => { if let Some(p) = pages.get(&cur) { let _ = p.1.evaluate_script("history.back()"); } }
                    "reload" => { if let Some(p) = pages.get(&cur) { let _ = p.1.evaluate_script("location.reload()"); } }
                    "open" | "home" => {
                        cur = id.to_string();
                        if let Some(p) = pages.get(&cur) {
                            if arg.is_empty() { let _ = p.1.evaluate_script("window.pf&&pf(1,0,400)"); }
                            else { let _ = p.1.load_url(arg); }
                        }
                        for (n, p) in &pages { let _ = p.1.set_visible(*n == cur); }
                        let _ = ui.set_bounds(rect(&window, 0.0, (!cur.is_empty()).then_some(BAR)));
                        let _ = ui.evaluate_script(&format!("shown({cur:?})"));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    })
}
