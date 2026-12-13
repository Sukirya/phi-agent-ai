use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tokio::process::Command;

const ALPINE_VERSION: &str = "3.22.8";
const GUEST_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Clone)]
struct RuntimePaths {
    base: PathBuf,
    native_libs: PathBuf,
}

impl RuntimePaths {
    fn rootfs(&self) -> PathBuf {
        self.base.join("rootfs")
    }
}

fn image() -> (&'static str, &'static str) {
    match std::env::consts::ARCH {
        "aarch64" => (
            "aarch64",
            "36091efacd083c1cf5a8c837272530bff4fc72db1fbfdef559f52de0d890bca4",
        ),
        "arm" => (
            "armv7",
            "a641f002abf617db94379110ffa798e0ed9903dbcec2bb1caa79df1fc7af8e8c",
        ),
        "x86" => (
            "x86",
            "8e30123124a53fde96125d4c45818f1c20adfcc32c7de7bfb0e3bc7c1b4d8f6e",
        ),
        "x86_64" => (
            "x86_64",
            "2d7f46af9b7e86ad64ebeba3fe9b75b62dd5b259e708afb2ab21268f627696e5",
        ),
        _ => unreachable!("Android runtime requires an Android-supported ABI"),
    }
}

fn image_marker() -> String {
    format!("alpine-{ALPINE_VERSION}-{}-v1", image().0)
}

fn ready(paths: &RuntimePaths) -> bool {
    let rootfs = paths.rootfs();
    fs::read_to_string(rootfs.join(".phi-image"))
        .ok()
        .as_deref()
        == Some(image_marker().as_str())
        && rootfs.join("bin/sh").symlink_metadata().is_ok()
        && rootfs.join("bin/busybox").is_file()
        && rootfs.join("sbin/apk").is_file()
}

fn install_archive(paths: &RuntimePaths, bytes: &[u8], expected: &str) -> Result<(), String> {
    let actual = hex::encode(Sha256::digest(bytes));
    if actual != expected {
        return Err("Alpine rootfs checksum mismatch; installation was not changed".into());
    }
    let stage = paths.base.join("rootfs.installing");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(bytes)));
    archive.set_preserve_ownerships(false);
    archive.set_preserve_permissions(false);
    archive
        .unpack(&stage)
        .map_err(|e| format!("Failed to unpack Alpine: {e}"))?;
    if stage.join("bin/sh").symlink_metadata().is_err() {
        return Err("Alpine image is missing bin/sh".into());
    }
    for required in [
        "bin/busybox",
        "sbin/apk",
        "etc/ssl/certs/ca-certificates.crt",
    ] {
        if !stage.join(required).is_file() {
            return Err(format!("Alpine image is missing {required}"));
        }
    }
    for directory in ["root", "tmp", "proc", "dev", "workspace", "etc/apk"] {
        fs::create_dir_all(stage.join(directory)).map_err(|e| e.to_string())?;
    }
    fs::write(stage.join("etc/apk/repositories"),
        "https://dl-cdn.alpinelinux.org/alpine/v3.22/main\nhttps://dl-cdn.alpinelinux.org/alpine/v3.22/community\n")
        .map_err(|e| e.to_string())?;
    fs::write(
        stage.join("etc/resolv.conf"),
        "nameserver 1.1.1.1\nnameserver 8.8.8.8\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        stage.join("etc/hosts"),
        "127.0.0.1 localhost\n::1 localhost\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(stage.join(".phi-image"), image_marker()).map_err(|e| e.to_string())?;
    let rootfs = paths.rootfs();
    if rootfs.exists() {
        fs::remove_dir_all(&rootfs).map_err(|e| e.to_string())?;
    }
    fs::rename(stage, rootfs).map_err(|e| e.to_string())
}

fn proot_command(paths: &RuntimePaths, workspace: &Path, script: &str) -> Command {
    #[cfg(unix)]
    use std::os::unix::process::CommandExt;

    let rootfs = paths.rootfs();
    let mut cmd = Command::new(paths.native_libs.join("libproot.so"));
    cmd.env_clear()
        .env("HOME", "/root")
        .env("PATH", GUEST_PATH)
        .env("TMPDIR", "/tmp")
        .env("TERM", "dumb")
        .env("LANG", "C.UTF-8")
        .env("SHELL", "/bin/sh")
        .env("USER", "root")
        .env("LOGNAME", "root")
        .env("PROOT_TMP_DIR", paths.base.join("tmp"))
        .env("PROOT_LOADER", paths.native_libs.join("libproot-loader.so"))
        .env("PROOT_NO_SECCOMP", "1")
        .args(["--kill-on-exit", "--link2symlink", "-0", "-r"])
        .arg(&rootfs)
        .args(["-b", "/dev:/dev", "-b", "/proc:/proc", "-b"])
        .arg(format!("{}:/dev/shm", rootfs.join("tmp").display()))
        .arg("-b")
        .arg(format!("{}:/workspace", workspace.display()))
        .arg("-b")
        .arg(workspace)
        .arg("-w")
        .arg(workspace)
        .args(["/bin/sh", "-c", script])
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.as_std_mut().process_group(0);
    cmd
}

#[cfg(target_os = "android")]
fn runtime_paths() -> Result<RuntimePaths, String> {
    use jni::objects::{JObject, JString};
    use jni::{jni_sig, jni_str};
    use std::sync::OnceLock;

    static PATHS: OnceLock<RuntimePaths> = OnceLock::new();
    if let Some(paths) = PATHS.get() {
        return Ok(paths.clone());
    }
    let context = ndk_context::android_context();
    // SAFETY: Android initializes these global references before Rust starts.
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    let paths = vm
        .attach_current_thread(|env| -> jni::errors::Result<RuntimePaths> {
            let app = unsafe { JObject::from_raw(env, context.context().cast()) };
            let files = env
                .call_method(
                    &app,
                    jni_str!("getFilesDir"),
                    jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?;
            let files = env
                .call_method(
                    &files,
                    jni_str!("getAbsolutePath"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let files = env.cast_local::<JString>(files)?;
            let base = PathBuf::from(files.mutf8_chars(&*env)?.to_str().as_ref()).join("linux");
            let info = env
                .call_method(
                    &app,
                    jni_str!("getApplicationInfo"),
                    jni_sig!("()Landroid/content/pm/ApplicationInfo;"),
                    &[],
                )?
                .l()?;
            let native = env
                .get_field(
                    &info,
                    jni_str!("nativeLibraryDir"),
                    jni_sig!("Ljava/lang/String;"),
                )?
                .l()?;
            let native = env.cast_local::<JString>(native)?;
            let native_libs = PathBuf::from(native.mutf8_chars(&*env)?.to_str().as_ref());
            Ok(RuntimePaths { base, native_libs })
        })
        .map_err(|e| format!("Cannot locate the app's Linux runtime: {e}"))?;
    Ok(PATHS.get_or_init(|| paths).clone())
}

#[cfg(target_os = "android")]
async fn prepare(
    paths: &RuntimePaths,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<(), String> {
    use std::time::Duration;

    for binary in ["libproot.so", "libproot-loader.so"] {
        if !paths.native_libs.join(binary).is_file() {
            return Err(format!(
                "The APK is missing {binary}; rebuild with the bundled Linux engine"
            ));
        }
    }
    fs::create_dir_all(paths.base.join("tmp")).map_err(|e| e.to_string())?;
    if ready(paths) {
        return Ok(());
    }
    let (arch, checksum) = image();
    let url = format!(
        "https://dl-cdn.alpinelinux.org/alpine/v3.22/releases/{arch}/alpine-minirootfs-{ALPINE_VERSION}-{arch}.tar.gz"
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".into()),
        response = client.get(url).send() => response,
    };
    let mut response = response
        .map_err(|e| format!("Alpine download failed: {e}"))?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err("cancelled".into()),
            chunk = response.chunk() => chunk.map_err(|e| e.to_string())?,
        };
        let Some(chunk) = chunk else { break };
        if bytes.len() + chunk.len() > 16 * 1024 * 1024 {
            return Err("Alpine download exceeds the image size limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let paths = paths.clone();
    tokio::task::spawn_blocking(move || install_archive(&paths, &bytes, checksum))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(target_os = "android")]
pub(crate) async fn command(
    workspace: &Path,
    script: &str,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<Command, String> {
    static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let paths = runtime_paths()?;
    let _guard = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".into()),
        guard = INSTALL.lock() => guard,
    };
    prepare(&paths, cancel).await?;
    if cancel.is_cancelled() {
        return Err("cancelled".into());
    }
    let workspace = workspace.canonicalize().map_err(|e| e.to_string())?;
    Ok(proot_command(&paths, &workspace, script))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    #[test]
    fn installation_checks_digest_and_preserves_workspace() {
        let base = std::env::temp_dir().join(format!("phi-linux-{}", uuid::Uuid::new_v4()));
        let paths = RuntimePaths {
            base: base.join("linux"),
            native_libs: base.join("native"),
        };
        let workspace = base.join("workspace");
        fs::create_dir_all(&workspace).unwrap();
        fs::write(workspace.join("keep.txt"), "user data").unwrap();
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for path in [
            "bin/busybox",
            "sbin/apk",
            "etc/ssl/certs/ca-certificates.crt",
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o755);
            header.set_size(4);
            header.set_cksum();
            archive
                .append_data(&mut header, path, &b"test"[..])
                .unwrap();
        }
        let mut shell = tar::Header::new_gnu();
        shell.set_mode(0o755);
        #[cfg(unix)]
        {
            shell.set_entry_type(tar::EntryType::Symlink);
            shell.set_link_name("/bin/busybox").unwrap();
            shell.set_size(0);
            shell.set_cksum();
            archive
                .append_data(&mut shell, "bin/sh", std::io::empty())
                .unwrap();
        }
        #[cfg(not(unix))]
        {
            shell.set_size(4);
            shell.set_cksum();
            archive
                .append_data(&mut shell, "bin/sh", &b"test"[..])
                .unwrap();
        }
        let bytes = archive.into_inner().unwrap().finish().unwrap();
        let checksum = hex::encode(Sha256::digest(&bytes));
        install_archive(&paths, &bytes, &checksum).unwrap();
        assert!(ready(&paths));
        fs::write(
            paths.rootfs().join("installed-package"),
            "keep on failed download",
        )
        .unwrap();
        assert!(install_archive(&paths, &bytes, "bad digest").is_err());
        assert!(paths.rootfs().join("installed-package").exists());
        fs::remove_file(paths.rootfs().join(".phi-image")).unwrap();
        assert!(!ready(&paths));
        install_archive(&paths, &bytes, &checksum).unwrap();
        assert_eq!(
            fs::read_to_string(workspace.join("keep.txt")).unwrap(),
            "user data"
        );
        let cmd = proot_command(&paths, &workspace, "printf '%s' \"$HOME\"");
        let cmd = cmd.as_std();
        assert_eq!(cmd.get_program(), paths.native_libs.join("libproot.so"));
        assert_eq!(cmd.get_args().last().unwrap(), "printf '%s' \"$HOME\"");
        assert!(cmd.get_envs().any(|(key, value)| key == "PROOT_LOADER"
            && value == Some(paths.native_libs.join("libproot-loader.so").as_os_str())));
        fs::remove_dir_all(base).unwrap();
    }
}
