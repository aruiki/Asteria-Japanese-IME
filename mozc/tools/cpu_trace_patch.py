"""エンジンのソースに、時間の記録を差し込む(比べるための枝でだけ使う。製品には入れない)。

  python mozc/tools/cpu_trace_patch.py <エンジンの作業ツリー>

記録は %USERPROFILE%/AppData/LocalLow/Asteria/engine-trace.txt に 1 行ずつ足す。
"""
import sys
from pathlib import Path

SRC = Path(sys.argv[1]) / "crates/asteria-engine/src"


def edit(name, pairs):
    path = SRC / name
    text = path.read_text(encoding="utf-8")
    for old, new in pairs:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: 差し込む所が {text.count(old)} か所: {old[:60]}")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8", newline="\n")


edit("knobs.rs", [("pub(crate) fn timing() -> bool {", '''pub(crate) fn note(line: &str) {
    use std::io::Write as _;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    static FILE: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    let start = *START.get_or_init(std::time::Instant::now);
    let file = FILE.get_or_init(|| {
        let dir = std::path::PathBuf::from(std::env::var_os("USERPROFILE")?).join("AppData/LocalLow/Asteria");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::OpenOptions::new().create(true).append(true).open(dir.join("engine-trace.txt")).ok().map(std::sync::Mutex::new)
    });
    if let Some(Ok(mut f)) = file.as_ref().map(|m| m.lock()) {
        let _ = writeln!(f, "{:.1}\\t{line}", start.elapsed().as_secs_f64() * 1000.0);
    }
}

pub(crate) fn timing() -> bool {''')])
edit("worker.rs", [
    ('''        let generation = self.generation.advance();
        let (reply, rx) = mpsc::channel();
''', '''        let generation = self.generation.advance();
        let (reply, rx) = mpsc::channel();
        let asked = std::time::Instant::now();
        knobs::note(&format!("ask\\t{generation}\\t{}\\t{}", request.reading, timeout.as_millis()));
'''),
    ('''            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => {
''', '''            Ok(r) => {
                knobs::note(&format!("done\\t{generation}\\t{:.1}", asked.elapsed().as_secs_f64() * 1000.0));
                r
            }
            Err(RecvTimeoutError::Timeout) => {
                knobs::note(&format!("timeout\\t{generation}\\t{:.1}", asked.elapsed().as_secs_f64() * 1000.0));
'''),
    ('''                if cancel.is_cancelled() {
                    continue;
                }
''', '''                knobs::note(&format!("take\\t{generation}\\t{}", cancel.is_cancelled()));
                if cancel.is_cancelled() {
                    continue;
                }
'''),
])
edit("choose.rs", [
    (".map(|m| scope.spawn(|| m.convert(input.left(), &hiragana)));", '''.map(|m| {
                    scope.spawn(|| {
                        let t = Instant::now();
                        let got = m.convert(input.left(), &hiragana);
                        knobs::note(&format!("mitsume\\t{}\\t{:.1}\\t{}", input.reading.chars().count(), ms(t.elapsed()), got.len()));
                        got
                    })
                });
            let t = Instant::now();'''),
    ('''            let hyps = generate_multi_boundary_sentences(&lattice, dict, n);
''', '''            let hyps = generate_multi_boundary_sentences(&lattice, dict, n);
            knobs::note(&format!("lattice\\t{}\\t{:.1}", input.reading.chars().count(), ms(t.elapsed())));
'''),
])
print("時間の記録を差し込んだ")
