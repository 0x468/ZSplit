#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(any(windows, test))]
mod placement;
use cpui::{App, FileDialog, Options, Ui};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};
use zsplit::{Mode, split};
const PAD: i32 = 24;
const WIDTH: i32 = 570 + 2 * PAD;
const INITIAL_HEIGHT: i32 = 540;
struct Job {
    out: PathBuf,
    stop: Arc<AtomicBool>,
    bytes: Arc<AtomicU64>,
    start: Instant,
    worker: thread::JoinHandle<std::io::Result<u64>>,
}
struct Gui {
    fitted: bool,
    recenter: bool,
    #[cfg(windows)]
    placed: bool,
    auto: bool,
    completed: Option<PathBuf>,
    input: String,
    parent: String,
    size: String,
    mode: Mode,
    status: String,
    total: u64,
    job: Option<Job>,
    progress: f64,
}
impl Gui {
    fn new() -> Self {
        Self {
            #[cfg(windows)]
            placed: false,
            fitted: false,
            recenter: false,
            auto: false,
            completed: None,
            input: String::new(),
            parent: String::new(),
            size: "256".into(),
            mode: Mode::Before,
            status: String::new(),
            total: 0,
            job: None,
            progress: 0.,
        }
    }
    fn choose(&mut self, p: PathBuf) {
        if let Some(s) = p.to_str() {
            self.input = s.into();
            self.parent = p
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_string_lossy()
                .into_owned();
            self.refresh()
        } else {
            self.status = "路径不是有效 Unicode".into()
        }
    }
    fn open_result(&mut self) {
        if let Some(path) = &self.completed {
            let program = if cfg!(windows) {
                "explorer.exe"
            } else if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            let result = std::path::absolute(path)
                .and_then(|p| std::process::Command::new(program).arg(p).spawn());
            match result {
                Ok(mut child) => {
                    thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                Err(e) => self.status = format!("已完成，打开目录失败 {e}"),
            }
        }
    }
    fn refresh(&mut self) {
        self.completed = None;
        self.total = std::fs::metadata(&self.input).map_or(0, |m| m.len());
        self.progress = 0.;
        self.status.clear()
    }
    fn limit(&self) -> Option<u64> {
        self.size
            .trim()
            .parse::<u64>()
            .ok()?
            .checked_mul(1048576)
            .filter(|v| *v > 0)
    }
    fn launch(&mut self) {
        self.completed = None;
        let Some(size) = self.limit() else {
            self.status = "请填写正整数 MiB".into();
            return;
        };
        let src = PathBuf::from(&self.input);
        if !src.is_file() {
            self.status = "请选择普通文件".into();
            return;
        }
        self.refresh();
        let dir = if self.parent.is_empty() {
            src.parent().unwrap().to_owned()
        } else {
            PathBuf::from(&self.parent)
        };
        let mut name = src.file_stem().unwrap().to_owned();
        name.push("_split");
        let out = dir.join(name);
        if out.exists() {
            self.status = "输出子目录已存在，请更换目录或移走旧分片".into();
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let bytes = Arc::new(AtomicU64::new(0));
        let (cancel, done, mode) = (stop.clone(), bytes.clone(), self.mode);
        let output = out.clone();
        let worker = thread::spawn(move || {
            split(&src, &out, size, mode, &cancel, |v, _, _| {
                done.store(v, Relaxed)
            })
        });
        self.job = Some(Job {
            out: output,
            stop,
            bytes,
            start: Instant::now(),
            worker,
        });
    }
    fn poll(&mut self) {
        let Some(j) = &self.job else { return };
        let n = j.bytes.load(Relaxed);
        let speed = n as f64 / j.start.elapsed().as_secs_f64().max(0.001);
        self.progress = n as f64 / self.total.max(n).max(1) as f64;
        self.status = if j.stop.load(Relaxed) {
            "正在取消并清理分片…".into()
        } else if n == 0 {
            "正在定位换行并准备写入…".into()
        } else {
            format!(
                "{:.1}%    {:.1} MiB/s    预计还需 {:.0} 秒",
                100. * self.progress,
                speed / 1048576.,
                self.total.saturating_sub(n) as f64 / speed
            )
        };
        if j.worker.is_finished() {
            let job = self.job.take().unwrap();
            self.status = match job.worker.join() {
                Ok(Ok(k)) => {
                    self.completed = Some(job.out);
                    self.progress = 1.;
                    format!("完成，共 {k} 个分片")
                }
                Ok(Err(e)) => {
                    self.progress = 0.;
                    e.to_string()
                }
                Err(_) => "工作线程异常，请检查输出目录".into(),
            };
            if self.auto {
                self.open_result()
            }
        }
    }
}
impl App for Gui {
    fn close_requested(&mut self, _: cpui::Window) -> bool {
        if let Some(j) = &self.job {
            j.stop.store(true, Relaxed);
            false
        } else {
            true
        }
    }
    fn ui(&mut self, ui: &mut Ui<'_>) {
        #[cfg(windows)]
        if !self.placed || self.recenter {
            self.placed = placement::place(ui, !self.placed);
        }
        self.recenter = false;
        self.poll();
        if self.job.is_none() {
            if let Some(p) = ui
                .dropped_files()
                .first()
                .or_else(|| ui.file_dialog_result("src")?.first())
            {
                self.choose(p.clone())
            }
            if let Some(p) = ui.file_dialog_result("dir").and_then(|v| v.first()) {
                if let Some(s) = p.to_str() {
                    self.parent = s.into();
                    self.completed = None;
                    self.progress = 0.;
                    self.status.clear()
                }
            }
        }
        let mut bottom = 0.;
        ui.column().p(PAD).gap(12).children(|ui| {
            let busy = self.job.is_some();
            ui.column().gap(12).disabled(busy).children(|ui| {
                ui.text("源文件").muted();
                let old = self.input.clone();
                ui.row().gap(10).children(|ui| {
                    ui.text_input(&mut self.input)
                        .placeholder("拖入日志文件，或输入路径")
                        .w(452);
                    if ui.button("选择文件").w(108).clicked() {
                        ui.show_file_dialog("src", FileDialog::open_file())
                    }
                });
                if old != self.input {
                    self.refresh()
                }
                ui.text("输出目录   /   自动新建「文件名_split」子目录")
                    .muted();
                ui.row().gap(10).children(|ui| {
                    let old = self.parent.clone();
                    ui.text_input(&mut self.parent)
                        .placeholder("默认与源文件同级")
                        .w(452);
                    if old != self.parent {
                        self.refresh()
                    }
                    if ui.button("更改目录").w(108).clicked() {
                        ui.show_file_dialog("dir", FileDialog::open_folder())
                    }
                });
                ui.text("分片大小   /   MiB").muted();
                ui.row().gap(8).children(|ui| {
                    for v in ["64", "128", "256", "512", "1024"] {
                        let b = ui.button(v).w(72);
                        if (if self.size == v {
                            b.primary()
                        } else {
                            b.outline()
                        })
                        .clicked()
                        {
                            self.size = v.into()
                        }
                    }
                    ui.text_input(&mut self.size)
                        .w(170)
                        .placeholder("自定义 MiB");
                });
                ui.text("拆分方式").muted();
                ui.row().gap(9).children(|ui| {
                    for (m, label) in [
                        (Mode::Before, "向前找换行"),
                        (Mode::After, "向后找换行"),
                        (Mode::Exact, "严格大小"),
                    ] {
                        let b = ui.button(label).w(184);
                        if (if self.mode == m {
                            b.primary()
                        } else {
                            b.outline()
                        })
                        .clicked()
                        {
                            self.mode = m
                        }
                    }
                });
                ui.text(match self.mode {
                    Mode::Before => "优先在目标大小内结束，单行过长时允许超出。",
                    Mode::After => "达到目标大小后写完当前行。",
                    Mode::Exact => "按字节切分，可能截断字符或日志行。",
                })
                .muted();
                if let Some(s) = self.limit() {
                    ui.text(format!(
                        "{:.2} MiB    /    按容量估算约 {} 份",
                        self.total as f64 / 1048576.,
                        self.total.div_ceil(s)
                    ));
                } else {
                    ui.text("请填写正整数 MiB");
                }
            });
            if busy {
                ui.request_repaint_after(Duration::from_millis(100));
            }
            ui.progress(self.progress).w(570);
            ui.row().gap(12).h(32).children(|ui| {
                ui.text(&self.status)
                    .w(450)
                    .truncate()
                    .tooltip(&self.status);
                if self.completed.is_some() && ui.button("打开目录").clicked() {
                    self.open_result()
                }
            });
            ui.checkbox(&mut self.auto, "完成后自动打开输出目录")
                .disabled(busy);
            if busy {
                if ui.button("取消拆分").w(570).clicked() {
                    self.job.as_ref().unwrap().stop.store(true, Relaxed)
                }
            } else {
                let action = ui.button("开始拆分").primary().w(570).response();
                let rect = action.rect();
                bottom = rect.y + rect.h;
                if action.clicked() {
                    self.launch();
                    ui.request_repaint()
                }
            }
        });
        // Response geometry belongs to the previous layout pass.
        if !self.fitted {
            if bottom > 0. {
                let height = bottom.ceil() + PAD as f32;
                self.fitted = true;
                if (ui.window_size().1 - height).abs() > 0.5 {
                    ui.set_window_size(WIDTH, height);
                    self.recenter = true;
                    ui.request_repaint();
                }
            } else {
                ui.request_repaint();
            }
        }
        // Last in paint order, absolute and non-selectable.
        ui.text("GWF")
            .text_size(36)
            .italic()
            .font_weight(cpui::FontWeight::BOLD)
            .text_color(cpui::Color::hex(0x7c70f0).alpha(0.09))
            .absolute()
            .right(-3)
            .bottom(0);
    }
}
fn main() -> Result<(), cpui::Error> {
    let mut app = Gui::new();
    if let Some(p) = std::env::args_os().nth(1) {
        app.choose(p.into())
    }
    cpui::run(
        Options::new("ZSplit")
            .icon(
                cpui::Bitmap::from_rgba(64, 64, include_bytes!("../assets/icon.rgba").as_slice())
                    .unwrap(),
            )
            .size(WIDTH, INITIAL_HEIGHT)
            .resizable(false),
        app,
    )
}
#[test]
fn gui_flow() {
    use cpui_test::{Harness, Role, Setup};
    let root = std::env::temp_dir().join(format!("zsplit-ui-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let src = root.join("example.log");
    std::fs::write(&src, b"hello\r\nworld").unwrap();
    let mut app = Gui::new();
    app.choose(src);
    let mut h = Harness::with(Setup::new().size(WIDTH, INITIAL_HEIGHT), app);
    let start = h.find(Role::Button, "开始拆分").unwrap().rect();
    assert_eq!(start.x, PAD as f32);
    assert_eq!(WIDTH as f32 - start.x - start.w, PAD as f32);
    assert!(start.y + start.h + PAD as f32 <= INITIAL_HEIGHT as f32);
    h.app.fitted = false;
    let (w, height) = h.frame().window_size.expect("measured startup size");
    assert_eq!(height, start.y + start.h + PAD as f32);
    h.resize(w, height);
    assert!(h.frame().window_size.is_none());
    assert!(!h.app.auto);
    assert!(h.find(Role::Button, "打开目录").is_none());
    h.click(Role::Button, "128");
    assert_eq!(h.app.size, "128");
    h.click(Role::Button, "严格大小");
    assert!(h.app.mode == Mode::Exact);
    // Find actual watermark ink over the flat, right-hand side of the button.
    let image = h.snapshot();
    let mut hit = None;
    for y in (start.y + start.h - 12.) as usize..(start.y + start.h - 2.) as usize {
        let row = &image.pixels[y * image.width as usize..];
        if let Some(x) = (500..584).find(|&x| row[x] != row[460]) {
            hit = Some((x as f32, y as f32));
            break;
        }
    }
    h.click_at(hit.expect("watermark must paint above the button"));
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(5));
        h.frame();
        if h.app.job.is_none() {
            break;
        }
    }
    assert_eq!(h.app.progress, 1.0, "{}", h.app.status);
    assert_eq!(
        std::fs::read(root.join("example_split/example.part000001.log")).unwrap(),
        b"hello\r\nworld"
    );
    assert_eq!(start.y, h.find(Role::Button, "开始拆分").unwrap().rect().y);
    assert_eq!(h.app.completed, Some(root.join("example_split")));
    h.frame();
    assert!(h.find(Role::Button, "打开目录").is_some());
    h.app.choose(root.join("new.log"));
    h.frame();
    assert!(h.find(Role::Button, "打开目录").is_none());
    std::fs::remove_dir_all(root).unwrap();
}
