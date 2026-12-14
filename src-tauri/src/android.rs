//! Android shell glue that must run before the node starts making requests.

use crate::run_lifetime::BackgroundWork;
use jni::objects::{JClass, JObject, JString};
use jni::{Env, JValue, jni_sig, jni_str};
use phi_i18n as i18n;
use std::sync::{Arc, Mutex, OnceLock, Weak};

static NODE: OnceLock<Weak<phi_node::Node>> = OnceLock::new();
static ACTIVE_RUNS: Mutex<BackgroundWork> = Mutex::new(BackgroundWork::new());

pub fn register_node(node: &Arc<phi_node::Node>) {
    let _ = NODE.set(Arc::downgrade(node));
}

/// Tao stores an Application in ndk-context, not a MainActivity. Resolve the
/// static bridge through its class loader so attached Rust threads work too.
fn with_bridge(
    call: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<()>,
) -> Result<(), String> {
    let context = ndk_context::android_context();
    // SAFETY: tao owns the VM and global Application reference for this process.
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| {
        let context = unsafe { JObject::from_raw(env, context.context().cast()) };
        let result = (|| {
            let loader = env
                .call_method(
                    &context,
                    jni_str!("getClassLoader"),
                    jni_sig!("()Ljava/lang/ClassLoader;"),
                    &[],
                )?
                .l()?;
            let name = env.new_string("com.sukirya.phi.AgentBridge")?;
            let class = env
                .call_method(
                    &loader,
                    jni_str!("loadClass"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                    &[JValue::from(&name)],
                )?
                .l()?;
            let class = env.cast_local::<JClass>(class)?;
            call(env, &class, &context)
        })();
        // Do not leave a pending Java exception on a reused native thread.
        if result.is_err() {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        result
    })
    .map_err(|error| {
        i18n::t_args(
            "Android background execution is unavailable: {error}",
            &[("error", error.to_string())],
        )
    })
}

pub fn recent_photos(request: bool) -> Result<String, String> {
    let mut json = String::new();
    with_bridge(|env, class, _| {
        let value = env
            .call_static_method(
                class,
                jni_str!("recentPhotos"),
                jni_sig!("(Z)Ljava/lang/String;"),
                &[JValue::Bool(request as jni::sys::jboolean)],
            )?
            .l()?;
        let value = env.cast_local::<JString>(value)?;
        json = value.mutf8_chars(&*env)?.to_str().to_string();
        Ok(())
    })?;
    Ok(json)
}

pub fn export_image(bytes: &[u8], mime: &str, destination: &str) -> Result<(), String> {
    with_bridge(|env, class, _| {
        let data = env.byte_array_from_slice(bytes)?;
        let mime = env.new_string(mime)?;
        let path = env.new_string(destination)?;
        env.call_static_method(
            class,
            jni_str!("exportImage"),
            jni_sig!("([BLjava/lang/String;Ljava/lang/String;)V"),
            &[
                JValue::from(&data),
                JValue::from(&mime),
                JValue::from(&path),
            ],
        )?;
        Ok(())
    })
}

pub fn background_app() -> Result<(), String> {
    with_bridge(|env, class, _context| {
        env.call_static_method(class, jni_str!("backgroundAgentApp"), jni_sig!("()V"), &[])?;
        Ok(())
    })
}

/// Protect the gap between accepting a send and publishing RunScheduled.
/// Dropping the guard balances failed sends and very fast completed runs too.
pub struct WorkReservation;

impl WorkReservation {
    pub fn acquire() -> Result<Self, String> {
        let mut state = ACTIVE_RUNS
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        with_bridge(|env, class, context| {
            let channel = env.new_string(i18n::t("Agent tasks"))?;
            let text = env.new_string(i18n::t(
                "Agent tasks are active. Tap to return to phi-agent.",
            ))?;
            let stop = env.new_string(i18n::t("Stop tasks"))?;
            env.call_static_method(
                class,
                jni_str!("prepareAgentWork"),
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
                &[
                    JValue::from(context),
                    JValue::from(&channel),
                    JValue::from(&text),
                    JValue::from(&stop),
                ],
            )?;
            Ok(())
        })?;
        state.reserve();
        Ok(Self)
    }
}

impl Drop for WorkReservation {
    fn drop(&mut self) {
        let mut state = ACTIVE_RUNS
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.release();
        if let Err(error) = with_bridge(|env, class, _context| {
            env.call_static_method(class, jni_str!("releaseAgentWork"), jni_sig!("()V"), &[])?;
            Ok(())
        }) {
            eprintln!("release Android work reservation: {error}");
        }
    }
}

/// Invoked synchronously in journal order, independently of UI subscribers.
pub fn on_run_event(record: &phi_kernel::event_bus::EventRecord) {
    let Some((id, active)) = crate::run_lifetime::transition(&record.payload) else {
        return;
    };
    // Keep the state change and JNI notification ordered against reservations.
    // With no opted-in work, events must not touch the optional Java bridge.
    let mut state = ACTIVE_RUNS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if !state.update(id, active) {
        return;
    }
    if let Err(error) = with_bridge(|env, class, _context| {
        let id = env.new_string(id)?;
        env.call_static_method(
            class,
            jni_str!("setAgentRun"),
            jni_sig!("(Ljava/lang/String;Z)V"),
            &[JValue::from(&id), JValue::from(active)],
        )?;
        Ok(())
    }) {
        eprintln!("update Android run lifetime: {error}");
    }
}

// This callback never uses the WebView and never holds the run-set lock while
// cancelling: cancellation can publish further terminal events.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sukirya_phi_AgentRunService_cancelAgentRuns(
    _env: *mut jni::sys::JNIEnv,
    _service: jni::sys::jobject,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(node) = NODE.get().and_then(Weak::upgrade) else {
            return;
        };
        let ids: Vec<String> = ACTIVE_RUNS
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .ids();
        for id in ids {
            node.cancel_run(&id);
        }
    }));
}

/// The image plugin caps uploads at 50 MiB; stop streaming a hostile provider
/// before the byte vector grows past what could ever be accepted.
const MAX_CONTENT_BYTES: usize = 50 * 1024 * 1024;
const READ_CHUNK: usize = 16 * 1024;

/// Register the JVM handles rustls needs to verify TLS peers through Android's
/// platform certificate verifier.
///
/// reqwest's rustls backend hands every server certificate to
/// `rustls-platform-verifier` on this target. The verifier panics on the first
/// HTTPS request unless it has been given the app's JVM and context, and
/// release builds abort on panic, which surfaces as an app crash.
pub fn init_platform_certificates() {
    let context = ndk_context::android_context();
    // SAFETY: tao initializes the ndk-context pointers before it invokes the
    // Rust entry point, and the application context is a global reference that
    // outlives the process.
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    let outcome = vm.attach_current_thread(|env| {
        let app_context = unsafe { JObject::from_raw(env, context.context().cast()) };
        rustls_platform_verifier::android::init_with_env(env, app_context)
    });
    if let Err(error) = outcome {
        eprintln!("failed to initialize the Android certificate verifier: {error}");
    }
}

enum ReadError {
    Jni(jni::errors::Error),
    TooLarge,
    Unreadable,
}

impl From<jni::errors::Error> for ReadError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

/// Read an image selected through Android's document picker.
///
/// The dialog plugin hands back `content://` URIs on Android; they are not
/// filesystem paths, so `std::fs` fails with ENOENT. The bytes live behind the
/// app's `ContentResolver`, so stream them out through JNI together with the
/// provider's display name for the attachment preview.
pub fn read_content_uri(uri: &str) -> Result<(Vec<u8>, String), String> {
    let context = ndk_context::android_context();
    // SAFETY: the ndk-context pointers are initialized before the Rust entry
    // point and remain valid for the life of the process.
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    let outcome = vm
        .attach_current_thread(|env| read_content_uri_with_env(env, context.context().cast(), uri));
    match outcome {
        Ok(result) => Ok(result),
        Err(ReadError::TooLarge) => Err(i18n::t("The selected image is too large to read")),
        Err(ReadError::Unreadable) => Err(i18n::t("The selected file could not be opened")),
        Err(ReadError::Jni(error)) => Err(i18n::t_args(
            "Failed to read the selected image: {error}",
            &[("error", error.to_string())],
        )),
    }
}

fn read_content_uri_with_env(
    env: &mut Env,
    context: *mut std::ffi::c_void,
    uri: &str,
) -> Result<(Vec<u8>, String), ReadError> {
    let context = unsafe { JObject::from_raw(env, context.cast()) };
    let resolver = env
        .call_method(
            &context,
            jni_str!("getContentResolver"),
            jni_sig!("()Landroid/content/ContentResolver;"),
            &[],
        )?
        .l()?;
    let uri_string = env.new_string(uri)?;
    let parsed = env
        .call_static_method(
            jni_str!("android/net/Uri"),
            jni_str!("parse"),
            jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
            &[JValue::from(&uri_string)],
        )?
        .l()?;

    let name = display_name(env, &resolver, &parsed).unwrap_or_else(|_| "image".to_string());
    let bytes = read_stream(env, &resolver, &parsed)?;
    Ok((bytes, name))
}

/// The picker's display name (`IMG_0042.jpg`). Best effort: the attachment
/// still works when a provider exposes no name.
fn display_name(env: &mut Env, resolver: &JObject, uri: &JObject) -> jni::errors::Result<String> {
    let column = env.new_string("_display_name")?;
    let null = JObject::null();
    let cursor = env
        .call_method(
            resolver,
            jni_str!("query"),
            jni_sig!(
                "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;"
            ),
            &[
                JValue::from(uri),
                JValue::from(&null),
                JValue::from(&null),
                JValue::from(&null),
                JValue::from(&null),
            ],
        )?
        .l()?;
    if cursor.is_null() {
        return Ok("image".to_string());
    }
    let outcome = (|| -> jni::errors::Result<Option<JString>> {
        let found = env
            .call_method(&cursor, jni_str!("moveToFirst"), jni_sig!("()Z"), &[])?
            .z()?;
        if !found {
            return Ok(None);
        }
        let index = env
            .call_method(
                &cursor,
                jni_str!("getColumnIndex"),
                jni_sig!("(Ljava/lang/String;)I"),
                &[JValue::from(&column)],
            )?
            .i()?;
        if index < 0 {
            return Ok(None);
        }
        let text = env
            .call_method(
                &cursor,
                jni_str!("getString"),
                jni_sig!("(I)Ljava/lang/String;"),
                &[JValue::Int(index)],
            )?
            .l()?;
        if text.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(text)?))
    })();
    let _ = env.call_method(&cursor, jni_str!("close"), jni_sig!("()V"), &[]);
    let Some(value) = outcome? else {
        return Ok("image".to_string());
    };
    let chars = value.mutf8_chars(&*env)?;
    let name = chars.to_str().trim().to_string();
    Ok(if name.is_empty() {
        "image".to_string()
    } else {
        name
    })
}

fn read_stream(env: &mut Env, resolver: &JObject, uri: &JObject) -> Result<Vec<u8>, ReadError> {
    let stream = env
        .call_method(
            resolver,
            jni_str!("openInputStream"),
            jni_sig!("(Landroid/net/Uri;)Ljava/io/InputStream;"),
            &[JValue::from(uri)],
        )?
        .l()?;
    if stream.is_null() {
        return Err(ReadError::Unreadable);
    }

    let buffer = env.new_byte_array(READ_CHUNK)?;
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let read = env
            .call_method(
                &stream,
                jni_str!("read"),
                jni_sig!("([B)I"),
                &[JValue::from(&buffer)],
            )?
            .i()?;
        if read <= 0 {
            break;
        }
        let read = read as usize;
        let mut chunk = [0 as jni::sys::jbyte; READ_CHUNK];
        buffer.get_region(&*env, 0, &mut chunk[..read])?;
        if bytes.len() + read > MAX_CONTENT_BYTES {
            let _ = env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[]);
            return Err(ReadError::TooLarge);
        }
        bytes.extend(chunk[..read].iter().map(|byte| *byte as u8));
    }
    env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(bytes)
}
