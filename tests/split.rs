use std::{
    fs,
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
};
use zsplit::{Mode::*, split};
#[test]
fn boundaries() {
    let dir = std::env::temp_dir().join(format!("zsplit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = dir.join("日志.log");
    let dst = dir.join("parts");
    let stop = AtomicBool::new(false);
    for (mode, data, size, lengths) in [
        (Before, &b"ab\r\ncd\r\nx"[..], 7, vec![4, 5]),
        (After, b"ab\r\ncd\r\nx", 7, vec![8, 1]),
        (Exact, b"abcxyz", 3, vec![3, 3]),
        (Before, b"123456\na", 2, vec![7, 1]),
        (After, b"x\ny\n", 2, vec![2, 2]),
        (Before, b"\xff\xfea\0\n\0z\0", 7, vec![6, 2]),
        (After, b"\xfe\xff\0a\0\n\0z", 3, vec![6, 2]),
        (Before, b"abc", 2, vec![3]),
    ] {
        fs::write(&src, data).unwrap();
        let n = split(&src, &dst, size, mode, &stop, |_, _, _| {}).unwrap();
        assert_eq!(n as usize, lengths.len());
        assert!(split(&src, &dst, size, mode, &stop, |_, _, _| {}).is_err());
        let mut all = vec![];
        for (i, l) in lengths.into_iter().enumerate() {
            let bytes = fs::read(dst.join(format!("日志.part{:06}.log", i + 1))).unwrap();
            assert_eq!(bytes.len(), l);
            all.extend(bytes)
        }
        assert_eq!(all, data);
        fs::remove_dir_all(&dst).unwrap();
    }
    fs::write(&src, vec![1; 3000000]).unwrap();
    assert!(
        split(&src, &dst, 100000, Exact, &stop, |_, _, _| stop
            .store(true, Ordering::Relaxed))
        .is_err()
    );
    assert!(!dst.exists());
    assert_eq!(fs::metadata(src).unwrap().len(), 3000000);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
#[ignore]
fn six_gib() {
    let dir = std::env::temp_dir().join(format!("big-zsplit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = dir.join("big.log");
    let dst = dir.join("parts");
    let len = 6u64 << 30;
    let mut f = fs::File::create_new(&src).unwrap();
    use std::io::Write;
    let mut block = vec![b'a'; 1 << 20];
    for i in (94..block.len()).step_by(95) {
        block[i] = 10
    }
    for k in 0..6144u32 {
        block[..4].copy_from_slice(&k.to_le_bytes());
        f.write_all(&block).unwrap()
    }
    drop(f);
    let t = std::time::Instant::now();
    let n = split(
        &src,
        &dst,
        256 << 20,
        Before,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    println!(
        "{n} parts {:?} {:?}",
        t.elapsed(),
        fs::read_to_string("/proc/self/status")
            .unwrap_or_default()
            .lines()
            .find(|s| s.starts_with("VmHWM"))
    );
    let mut orig = fs::File::open(&src).unwrap();
    let mut buf = vec![0; block.len()];
    let mut total = 0;
    for i in 1..=n {
        let mut p = fs::File::open(dst.join(format!("big.part{i:06}.log"))).unwrap();
        loop {
            let b = p.read(&mut buf).unwrap();
            if b == 0 {
                break;
            }
            orig.read_exact(&mut block[..b]).unwrap();
            assert!(buf[..b] == block[..b]);
            total += b as u64;
            if i < n && b < buf.len() {
                assert_eq!(buf[b - 1], 10)
            }
        }
    }
    assert_eq!(total, len);
    fs::remove_dir_all(dir).unwrap()
}
