use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Before,
    After,
    Exact,
}
fn check(stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(io::Error::other("已取消"));
    }
    Ok(())
}
// Search in bounded windows, including on a file consisting of one very long line.
struct Reader<'a> {
    file: File,
    len: u64,
    buf: Vec<u8>,
    stop: &'a AtomicBool,
    lf: &'static [u8],
}
impl Reader<'_> {
    fn cut(&mut self, start: u64, size: u64, mode: Mode) -> io::Result<u64> {
        let goal = start.saturating_add(size).min(self.len);
        if goal == self.len || mode == Mode::Exact {
            return Ok(goal);
        }
        let step = self.lf.len() as u64;
        let target = goal - goal % step;
        let floor = if mode == Mode::Before {
            start
        } else {
            target.saturating_sub(step).max(start)
        };
        let mut end = target;
        while end > floor {
            check(self.stop)?;
            let left = end.saturating_sub(self.buf.len() as u64).max(floor);
            self.file.seek(SeekFrom::Start(left))?;
            let buf = &mut self.buf[..(end - left) as usize];
            self.file.read_exact(buf)?;
            if let Some(i) = buf.chunks_exact(step as usize).rposition(|s| s == self.lf) {
                return Ok(left + (i as u64 + 1) * step);
            }
            end = left;
        }
        let mut pos = target;
        self.file.seek(SeekFrom::Start(pos))?;
        while pos < self.len {
            check(self.stop)?;
            let n = (self.len - pos).min(self.buf.len() as u64) as usize;
            self.file.read_exact(&mut self.buf[..n])?;
            if let Some(i) = self.buf[..n]
                .chunks_exact(step as usize)
                .position(|s| s == self.lf)
            {
                return Ok(pos + (i as u64 + 1) * step);
            }
            pos += n as u64;
        }
        Ok(self.len)
    }
}
pub fn split(
    input: &Path,
    out: &Path,
    size: u64,
    mode: Mode,
    stop: &AtomicBool,
    mut report: impl FnMut(u64, u64, u64),
) -> io::Result<u64> {
    let mut file = File::open(input)?;
    let meta = file.metadata()?;
    let len = meta.len();
    if !meta.is_file() || len == 0 || size == 0 {
        return Err(io::Error::other("请选择非空普通文件并填写正数大小"));
    }
    let mut bom = [0; 2];
    if len >= 2 {
        file.read_exact(&mut bom)?
    }
    let lf: &[u8] = match bom {
        [255, 254] => b"\n\0",
        [254, 255] => b"\0\n",
        _ => b"\n",
    };
    let mut r = Reader {
        file,
        len,
        buf: vec![0; 1024 * 1024],
        stop,
        lf,
    };
    check(stop)?;
    fs::create_dir(out)?;
    let mut count = 0u64;
    let part = |i: u64| {
        let mut name = input.file_stem().unwrap().to_owned();
        name.push(format!(".part{i:06}"));
        if let Some(ext) = input.extension() {
            name.push(".");
            name.push(ext)
        }
        out.join(name)
    };
    let result = (|| {
        let mut pos = 0;
        while pos < len {
            check(stop)?;
            let end = r.cut(pos, size, mode)?;
            r.file.seek(SeekFrom::Start(pos))?;
            let mut f = File::create_new(part(count + 1))?;
            count += 1;
            while pos < end {
                check(stop)?;
                let n = (end - pos).min(r.buf.len() as u64) as usize;
                r.file.read_exact(&mut r.buf[..n])?;
                f.write_all(&r.buf[..n])?;
                pos += n as u64;
                report(pos, len, count);
            }
            f.flush()?;
        }
        check(stop)?;
        let now = r.file.metadata()?;
        if now.len() != len || now.modified().ok() != meta.modified().ok() {
            return Err(io::Error::other("源文件发生变化，请使用静态副本"));
        }
        Ok(count)
    })();
    if result.is_err() {
        for i in 1..=count {
            let _ = fs::remove_file(part(i));
        }
        if fs::remove_dir(out).is_err() {
            return Err(io::Error::other(format!(
                "{}，请检查残留文件 {}",
                result.unwrap_err(),
                out.display()
            )));
        }
    }
    result
}
