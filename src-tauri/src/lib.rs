//! Mind Note — native shell around the web app in `web/`.
//! The window floats near the cursor, the tray item lives in the menu bar,
//! and these commands give the page files, a global shortcut and the local LLM (Ollama).

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use tauri::image::Image;
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const DEFAULT_SHORTCUT: &str = "Control+Shift+A";
const OLLAMA: &str = "http://127.0.0.1:11434";

struct CurrentShortcut(Mutex<Option<String>>);

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn expand(p: &str) -> PathBuf {
    if p == "~" {
        home()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else if p.starts_with('/') {
        PathBuf::from(p)
    } else {
        home().join(p)
    }
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Keep a physical rectangle inside a monitor, with a margin and room for the menu bar.
fn clamp_into(x: i32, y: i32, w: i32, h: i32, mon: &tauri::Monitor) -> (i32, i32) {
    let s = mon.scale_factor();
    let mp = mon.position();
    let ms = mon.size();
    let margin = (8.0 * s) as i32;
    let top = (32.0 * s) as i32;
    let lo_x = mp.x + margin;
    let hi_x = (mp.x + ms.width as i32 - w - margin).max(lo_x);
    let lo_y = mp.y + top;
    let hi_y = (mp.y + ms.height as i32 - h - margin).max(lo_y);
    (x.max(lo_x).min(hi_x), y.max(lo_y).min(hi_y))
}

fn place_centered(app: &AppHandle, w: &WebviewWindow, width: f64, height: f64) {
    let _ = w.set_size(LogicalSize::new(width, height));
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|c| app.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| w.current_monitor().ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten());
    match monitor {
        Some(m) => {
            let s = m.scale_factor();
            let mp = m.position();
            let ms = m.size();
            let pw = (width * s) as i32;
            let ph = (height * s) as i32;
            // a little above the middle, where a new window usually opens
            let x = mp.x + (ms.width as i32 - pw) / 2;
            let y = mp.y + ((ms.height as i32 - ph) as f64 * 0.42) as i32;
            let (x, y) = clamp_into(x, y, pw, ph, &m);
            let _ = w.set_position(PhysicalPosition::new(x, y));
        }
        None => {
            let _ = w.center();
        }
    }
}

/// The global shortcut: open the launcher by the cursor, or put the window away.
fn summon(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let visible = w.is_visible().unwrap_or(false);
        let focused = w.is_focused().unwrap_or(false);
        if visible && focused {
            // let the page save what is open, then it calls win_hide
            let _ = w.emit("hide-request", ());
            return;
        }
        place_centered(app, &w, 364.0, 300.0);
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("summon", ());
    }
}

#[tauri::command]
fn win_hide(app: AppHandle) {
    if let Some(w) = main_window(&app) {
        let _ = w.hide();
    }
}

#[tauri::command]
fn win_show(app: AppHandle) {
    if let Some(w) = main_window(&app) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Resize around the window's centre, so a growing window opens out in place.
#[tauri::command]
fn win_resize(app: AppHandle, width: f64, height: f64) {
    let Some(w) = main_window(&app) else { return };
    let mon = w.current_monitor().ok().flatten();
    let (mut width, mut height) = (width, height);
    if let Some(m) = &mon {
        let s = m.scale_factor();
        let ms = m.size();
        width = width.min(ms.width as f64 / s - 16.0);
        height = height.min(ms.height as f64 / s - 48.0);
    }
    let before = (w.outer_position(), w.outer_size());
    let _ = w.set_size(LogicalSize::new(width, height));
    if let (Some(m), (Ok(pos), Ok(size))) = (mon, before) {
        let s = m.scale_factor();
        let (pw, ph) = ((width * s) as i32, (height * s) as i32);
        let cx = pos.x + size.width as i32 / 2;
        let cy = pos.y + size.height as i32 / 2;
        let (x, y) = clamp_into(cx - pw / 2, cy - ph / 2, pw, ph, &m);
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}

#[tauri::command]
fn set_shortcut(app: AppHandle, accel: String, state: tauri::State<CurrentShortcut>) -> Result<bool, String> {
    let gs = app.global_shortcut();
    let previous = state.0.lock().map_err(|e| e.to_string())?.clone();
    let _ = gs.unregister_all();
    match gs.register(accel.as_str()) {
        Ok(_) => {
            *state.0.lock().map_err(|e| e.to_string())? = Some(accel);
            Ok(true)
        }
        Err(e) => {
            if let Some(p) = previous {
                let _ = gs.register(p.as_str());
            }
            Err(e.to_string())
        }
    }
}

#[tauri::command]
fn win_on_top(app: AppHandle, on: bool) {
    if let Some(w) = main_window(&app) {
        let _ = w.set_always_on_top(on);
    }
}

#[tauri::command]
fn home_dir() -> String {
    home().to_string_lossy().to_string()
}

#[tauri::command]
fn fs_mkdir(path: String) -> Result<(), String> {
    std::fs::create_dir_all(expand(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn fs_write(path: String, data: String, mtime: Option<f64>) -> Result<(), String> {
    let p = expand(&path);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, data).map_err(|e| e.to_string())?;
    // keep the note's own date on the file, so Obsidian and Finder sort it like the original
    if let Some(ms) = mtime {
        if ms > 0.0 {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64);
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&p) {
                let _ = f.set_modified(t);
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn fs_read(path: String) -> Result<String, String> {
    std::fs::read_to_string(expand(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn fs_exists(path: String) -> bool {
    expand(&path).exists()
}

#[tauri::command]
fn fs_rename(from: String, to: String) -> Result<(), String> {
    let to = expand(&to);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(expand(&from), to).map_err(|e| e.to_string())
}

/// Move a file to the Trash rather than deleting it.
#[tauri::command]
fn fs_trash(path: String) -> Result<(), String> {
    let p = expand(&path);
    if !p.exists() {
        return Ok(());
    }
    let trash = home().join(".Trash");
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "item".into());
    let mut dest = trash.join(&name);
    let mut i = 1;
    while dest.exists() {
        dest = trash.join(format!("{} {}", i, name));
        i += 1;
    }
    std::fs::rename(&p, dest).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    std::process::Command::new("open").arg(expand(&path)).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Reads every note from Apple Notes (synced from the iPhone through iCloud) as JSON:
/// id, title, HTML body, created / modified dates, folder path. Locked notes come back without a body.
const NOTES_JXA: &str = r#"
ObjC.import('Foundation');
const app = Application('Notes');
app.includeStandardAdditions = false;
const DIR = __DIR__;
const fm = $.NSFileManager.defaultManager;
fm.createDirectoryAtPathWithIntermediateDirectoriesAttributesError(DIR, true, $(), $());
const out = [], seen = {};
const skip = /^(Recently Deleted|最近削除した項目)$/;
const IMG = /\.(jpe?g|png|heic|heif|gif|webp|tiff?|bmp)$/i;
const escH = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
function h32(s) { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return (h >>> 0).toString(36); }
// pictures inside a note come as data: URIs; each is written to a file, named after its content
function saveData(b64, ext) {
  const name = 'img-' + h32(b64) + b64.length.toString(36) + '.' + ext;
  const path = DIR + '/' + name;
  if (!fm.fileExistsAtPath(path)) {
    const d = $.NSData.alloc.initWithBase64EncodedStringOptions(b64, $.NSDataBase64DecodingIgnoreUnknownCharacters);
    if (!d || d.isNil() || !d.writeToFileAtomically(path, true)) return null;
  }
  return name;
}
const stats = { inline: 0, saved: 0, holes: 0, failed: 0, errors: [] };
const oops = e => { const m = String(e && e.message || e); if (stats.errors.length < 4 && stats.errors.indexOf(m) < 0) stats.errors.push(m); };
// 1. pictures written into the HTML as data: URIs → files, named after their content
function pictures(body) {
  return body.replace(/<img\b[^>]*?src\s*=\s*["']\s*data:image\/([a-z0-9.+-]+)\s*;\s*base64\s*,([^"']+)["'][^>]*>/gi, (m, t, b) => {
    const ext = t.toLowerCase().replace('jpeg', 'jpg').replace('svg+xml', 'svg').replace(/[^a-z0-9]/g, '');
    let n = null; try { n = saveData(b.replace(/\s+/g, ''), ext); } catch (e) { oops(e); }
    if (n) { stats.inline++; return '<img src="mnimg:' + n + '">'; }
    stats.failed++; return '<span>［画像］</span>';
  });
}
// 2. pictures Notes keeps as attachments (the HTML only holds a placeholder): saved with Notes' own "save"
function saveAtt(a) {
  let nm = '', id = '', url = '';
  try { nm = a.name() || ''; } catch (e) {}
  try { id = a.id(); } catch (e) { id = nm; }
  try { url = a.url() || ''; } catch (e) {}
  if (url && !nm.match(/\.[a-z0-9]{2,5}$/i)) return { html: '<div><a href="' + escH(url) + '">' + escH(nm || url) + '</a></div>' };
  const ext = ((nm.match(/\.([a-z0-9]{2,5})$/i) || [])[1] || '').toLowerCase();
  if (ext && !IMG.test(nm)) return { html: '<div>［添付: ' + escH(nm) + '］</div>' };
  const name = 'att-' + h32(String(id)) + (ext ? '.' + ext.replace('jpeg', 'jpg') : '');
  const path = DIR + '/' + name;
  if (!fm.fileExistsAtPath(path)) {
    try { app.save(a, { in: Path(path) }); } catch (e) { oops(e); try { a.save({ in: Path(path) }); } catch (e2) { oops(e2); } }
  }
  if (fm.fileExistsAtPath(path)) { stats.saved++; return { html: '<div><img src="mnimg:' + name + '"></div>' }; }
  stats.failed++; return { html: '<div>［画像' + (nm ? ': ' + escH(nm) : '') + '］</div>' };
}
function withPictures(note, body, attCount) {
  const before = stats.inline;
  body = pictures(body);
  const inline = stats.inline > before;
  // what is left of images / objects are placeholders for attachments, in the order they appear
  const holes = [];
  body = body.replace(/<img\b(?![^>]*mnimg:)[^>]*>|<object\b[\s\S]*?<\/object>|<object\b[^>]*\/>|<attachment\b[^>]*>(?:[\s\S]*?<\/attachment>)?/gi, m => { holes.push(m); return '\u0001' + (holes.length - 1) + '\u0001'; });
  stats.holes += holes.length;
  let saved = [];
  if (!inline && (holes.length || attCount)) {
    let list = []; try { list = note.attachments(); } catch (e) { oops(e); }
    saved = list.map(saveAtt);
  }
  let k = 0;
  body = body.replace(/\u0001(\d+)\u0001/g, () => k < saved.length ? saved[k++].html : '<span>［画像］</span>');
  while (k < saved.length) body += saved[k++].html;
  return body;
}
function pathOf(f) {
  const parts = [f.name()];
  try { let c = f.container(); while (c && c.class && c.class() === 'folder') { parts.unshift(c.name()); c = c.container(); } } catch (e) {}
  return parts.join('/');
}
function take(f) {
  let name; try { name = f.name(); } catch (e) { return; }
  if (skip.test(name)) return;
  const path = pathOf(f), ns = f.notes;
  let ids = [];
  try { ids = ns.id(); } catch (e) { return; }
  let names = [], cds = [], mds = [], locked = [], bodies = null, atts = null;
  try { names = ns.name(); cds = ns.creationDate(); mds = ns.modificationDate(); } catch (e) {}
  try { locked = ns.passwordProtected(); } catch (e) { locked = ids.map(() => false); }
  try { bodies = ns.body(); } catch (e) { bodies = null; }
  try { atts = ns.attachments.name(); } catch (e) { atts = null; }
  for (let i = 0; i < ids.length; i++) {
    if (seen[ids[i]]) continue; seen[ids[i]] = 1;
    let body = null;
    if (!locked[i]) { if (bodies) body = bodies[i]; else { try { body = ns[i].body(); } catch (e) { body = null; } } }
    if (body) { try { body = withPictures(ns[i], body, atts ? (atts[i] || []).length : 1); } catch (e) { oops(e); } }
    out.push({ id: ids[i], name: names[i] || '', body: body, created: cds[i] ? cds[i].toISOString() : null, modified: mds[i] ? mds[i].toISOString() : null, folder: path, locked: !!locked[i] });
  }
}
for (const acc of app.accounts()) { let fs = []; try { fs = acc.folders(); } catch (e) {} for (const f of fs) take(f); }
JSON.stringify({ dir: DIR, notes: out, stats: stats });
"#;

fn notes_media_dir() -> PathBuf {
    home().join("Library/Application Support/dev.mindnote.app/notes-media")
}

/// Pictures taken out of Apple Notes are read back here once they are stored inside Mind Note.
#[tauri::command]
fn notes_media_clear() {
    let _ = std::fs::remove_dir_all(notes_media_dir());
}

#[tauri::command]
fn fs_read_b64(path: String) -> Result<String, String> {
    use base64::Engine;
    let data = std::fs::read(expand(&path)).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(data))
}

#[tauri::command]
fn fs_write_b64(path: String, data: String) -> Result<(), String> {
    use base64::Engine;
    let p = expand(&path);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| e.to_string())?;
    std::fs::write(p, bytes).map_err(|e| e.to_string())
}

#[tauri::command]
async fn apple_notes_export() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let dir = notes_media_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let script = NOTES_JXA.replace("__DIR__", &serde_json::to_string(&dir.to_string_lossy()).unwrap());
        let out = std::process::Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Models installed in Ollama, as Ollama's own JSON.
#[tauri::command]
async fn llm_tags() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        ureq::get(&format!("{OLLAMA}/api/tags"))
            .timeout(Duration::from_secs(3))
            .call()
            .map_err(|e| e.to_string())?
            .into_string()
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Stream a chat from Ollama: every NDJSON line goes to the page through the channel.
#[tauri::command]
async fn llm_chat(body: String, on_event: Channel<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let resp = ureq::post(&format!("{OLLAMA}/api/chat"))
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(600))
            .send_string(&body)
            .map_err(|e| e.to_string())?;
        let reader = BufReader::new(resp.into_reader());
        for line in reader.lines() {
            let line = line.map_err(|e| e.to_string())?;
            if !line.trim().is_empty() {
                on_event.send(line).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        summon(app);
                    }
                })
                .build(),
        )
        .manage(CurrentShortcut(Mutex::new(None)))
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            if handle.global_shortcut().register(DEFAULT_SHORTCUT).is_ok() {
                if let Ok(mut cur) = app.state::<CurrentShortcut>().0.lock() {
                    *cur = Some(DEFAULT_SHORTCUT.to_string());
                }
            }

            let new_i = MenuItem::with_id(app, "new", "新規", true, None::<&str>)?;
            let lib_i = MenuItem::with_id(app, "lib", "ライブラリ", true, None::<&str>)?;
            let set_i = MenuItem::with_id(app, "settings", "設定…", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Mind Note を終了", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&new_i, &lib_i, &sep, &set_i, &quit_i])?;
            TrayIconBuilder::with_id("main")
                .icon_templated(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
                .tooltip("Mind Note")
                .menu(&menu)
                .on_menu_event(|app, event| {
                    let id = event.id().as_ref().to_string();
                    if id == "quit" {
                        app.exit(0);
                        return;
                    }
                    if let Some(w) = main_window(app) {
                        let size = w.inner_size().ok().zip(w.scale_factor().ok());
                        let (lw, lh) = size.map(|(sz, f)| (sz.width as f64 / f, sz.height as f64 / f)).unwrap_or((364.0, 300.0));
                        if id == "new" {
                            place_centered(app, &w, 364.0, 300.0);
                        } else {
                            place_centered(app, &w, lw, lh);
                        }
                        let _ = w.show();
                        let _ = w.set_focus();
                        let _ = w.emit("tray", id);
                    }
                })
                .build(app)?;

            // first launch: show the window in the middle of the screen
            if let Some(w) = main_window(&handle) {
                place_centered(&handle, &w, 364.0, 300.0);
                let _ = w.show();
                let _ = w.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            win_hide, win_show, win_resize, win_on_top, set_shortcut, home_dir, fs_mkdir, fs_write, fs_read, fs_exists,
            fs_rename, fs_trash, open_path, llm_tags, llm_chat, apple_notes_export, notes_media_clear, fs_read_b64, fs_write_b64
        ])
        .run(tauri::generate_context!())
        .expect("error while running Mind Note");
}
