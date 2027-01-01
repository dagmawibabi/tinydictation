//! What Kotlin's `Engine` calls: loading a model, and turning audio into the text so far.

mod text;

use jni::JNIEnv;
use jni::objects::{JClass, JFloatArray, JString};
use jni::sys::{jint, jlong, jstring};
use tinyasr::{Models, Session};

use text::Text;

struct Dictation {
    /// Borrows the model behind `load`'s pointer: Kotlin closes every dictation before it frees the model.
    session: Session<'static>,
    text: Text,
}

fn fail(env: &mut JNIEnv, e: impl AsRef<str>) -> jlong {
    let _ = env.throw_new("java/io/IOException", e);
    0
}

fn string(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_tinydictation_Engine_load(mut env: JNIEnv, _: JClass, asr: JString, vad: JString, threads: jint) -> jlong {
    let (asr, vad) = (string(&mut env, &asr), string(&mut env, &vad));
    match Models::load_file(&asr, &vad) {
        Ok(mut m) => {
            m.set_threads(threads.max(1) as usize);
            Box::into_raw(Box::new(m)) as jlong
        }
        Err(e) => fail(&mut env, e),
    }
}

/// # Safety
/// `models` comes from `load`, is not used again, and has no open dictation.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_tinydictation_Engine_free(_: JNIEnv, _: JClass, models: jlong) {
    // SAFETY: see above.
    drop(unsafe { Box::from_raw(models as *mut Models) });
}

/// # Safety
/// `models` comes from `load` and outlives the dictation.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_tinydictation_Engine_open(mut env: JNIEnv, _: JClass, models: jlong, language: JString) -> jlong {
    let language = string(&mut env, &language);
    // SAFETY: see above.
    let models: &'static Models = unsafe { &*(models as *const Models) };
    match Session::new(models, &language, Default::default()) {
        Ok(session) => Box::into_raw(Box::new(Dictation { session, text: Text::default() })) as jlong,
        Err(e) => fail(&mut env, e),
    }
}

/// Hears the first `n` samples of `audio`. Returns the text so far, or null if it did not change.
///
/// # Safety
/// `dictation` comes from `open`, and only one thread uses it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_tinydictation_Engine_push(env: JNIEnv, _: JClass, dictation: jlong, audio: JFloatArray, n: jint) -> jstring {
    // SAFETY: see above.
    let d = unsafe { &mut *(dictation as *mut Dictation) };
    let mut pcm = vec![0f32; n.max(0) as usize];
    if env.get_float_array_region(&audio, 0, &mut pcm).is_err() {
        return std::ptr::null_mut(); // Java's exception is pending
    }
    if d.text.add(d.session.push(&pcm)) { java(&env, &d.text.now()) } else { std::ptr::null_mut() }
}

/// The final text.
///
/// # Safety
/// As `push`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_tinydictation_Engine_finish(env: JNIEnv, _: JClass, dictation: jlong) -> jstring {
    // SAFETY: see above.
    let d = unsafe { &mut *(dictation as *mut Dictation) };
    d.text.add(d.session.finish());
    java(&env, &d.text.now())
}

/// # Safety
/// `dictation` comes from `open` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_tinydictation_Engine_close(_: JNIEnv, _: JClass, dictation: jlong) {
    // SAFETY: see above.
    drop(unsafe { Box::from_raw(dictation as *mut Dictation) });
}

fn java(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}
