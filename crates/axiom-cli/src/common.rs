use axiom_language::{MAX_BYTES, Program};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

#[cfg(all(
    feature = "musl-allocator",
    target_os = "linux",
    target_env = "musl",
    target_arch = "x86_64"
))]
#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;
pub(super) fn error(code: &str, message: impl ToString) -> Value {
    json!({"code":code,"message":message.to_string()})
}
pub(super) fn io_error(e: std::io::Error) -> Value {
    error("IO", e)
}
pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Value> {
    write_and_sync(path, bytes, fs::File::sync_all)
}

fn write_and_sync(
    path: &Path,
    bytes: &[u8],
    sync: impl FnOnce(&fs::File) -> std::io::Result<()>,
) -> Result<(), Value> {
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // The writer owns the new file until sync_all returns. No reader
        // should consume a partial model. All writes go forward in one pass.
        const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
        options
            .share_mode(0)
            .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN);
    }
    let mut out = options.open(path).map_err(|e| {
        error(
            "IO",
            format!("{}: {e} (choose an unused output name)", path.display()),
        )
    })?;
    if let Err(e) = out.write_all(bytes).and_then(|_| sync(&out)) {
        drop(out);
        let _ = fs::remove_file(path);
        return Err(io_error(e));
    }
    Ok(())
}

// Keep the original bytes for a possible handoff. Never reopen a model
// after deciding which evaluator to run, including for pipes.
pub(super) fn read_source(file: &str) -> Result<String, Value> {
    let mut text = String::new();
    let limit = (MAX_BYTES + 1) as u64;
    if file == "--stdin" {
        std::io::stdin()
            .lock()
            .take(limit)
            .read_to_string(&mut text)
    } else {
        // Start with space for a small source file. On Windows this avoids
        // several short reads while the buffer grows. Still read through EOF
        // or the same bounded sentinel, including for non-seekable paths.
        #[cfg(windows)]
        text.reserve(4096);
        fs::File::open(file)
            .map_err(io_error)?
            .take(limit)
            .read_to_string(&mut text)
    }
    .map_err(io_error)?;
    Ok(text)
}

pub(super) fn parse(text: &str) -> Result<Program, Value> {
    axiom_language::parse(text).map_err(|e| json!(e))
}

pub(super) fn failure(e: Value, structured: bool) -> ExitCode {
    if structured {
        println!("{}", json!({"status":"error","diagnostic":e}))
    } else {
        if let Some(s) = e.get("span") {
            eprint!("{}:{}: ", s["line"], s["column"])
        }
        eprintln!(
            "{}: {}",
            e["code"].as_str().unwrap_or("ERROR"),
            e["message"].as_str().unwrap_or_default()
        )
    }
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io, time::SystemTime};

    #[test]
    fn named_sources_preserve_utf8_and_the_size_sentinel() {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("reader-{}-{stamp}", std::process::id()));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        let check = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            fs::write(&path, bytes).unwrap();
            let response = read_source(path.to_str().unwrap());
            fs::remove_file(path).unwrap();
            response
        };
        for len in [0, 18, 4095, 4096, 4097, MAX_BYTES, MAX_BYTES + 73] {
            let source = " ".repeat(len);
            let loaded = check(&format!("input-{len}.ax"), source.as_bytes()).unwrap();
            assert_eq!(loaded, source[..len.min(MAX_BYTES + 1)]);
            if len > MAX_BYTES {
                assert!(parse(&loaded).is_err());
            }
        }
        let split = format!("#{}π\npart = box(2,1,3)\n", " ".repeat(4094));
        assert_eq!(check("split.ax", split.as_bytes()).unwrap(), split);
        assert_eq!(check("malformed.ax", &[0xff]).unwrap_err()["code"], "IO");
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn fresh_output_requires_a_successful_sync() {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("writer-{}-{stamp}", std::process::id()));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        let refused = dir.join("failed.bin");
        let bytes = b"complete payload";
        let failure = write_and_sync(&refused, bytes, |file| {
            assert_eq!(file.metadata()?.len(), bytes.len() as u64);
            #[cfg(windows)]
            assert_eq!(
                fs::File::open(&refused).unwrap_err().raw_os_error(),
                Some(32)
            );
            Err(io::Error::other("injected sync failure"))
        })
        .unwrap_err();
        assert_eq!(failure["code"], "IO");
        assert_eq!(failure["message"], "injected sync failure");
        assert!(!refused.exists());
        let dest = dir.join("ok.bin");
        write_new(&dest, bytes).unwrap();
        assert!(write_new(&dest, b"replacement").is_err());
        assert_eq!(fs::read(&dest).unwrap(), bytes);
        fs::remove_file(dest).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
