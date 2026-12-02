//! Android-only JNI adapter. The portable core has no JNI dependency.
#![cfg(target_os = "android")]
#![allow(non_snake_case)]
use jni_sys::{jclass, jfloat, jfloatArray, jint, jlong, jobject, jstring, JNIEnv};
use std::{ffi::c_void, mem::size_of, ptr};

fn state(handle: jlong) -> *mut c_void {
    handle as usize as *mut c_void
}

#[no_mangle]
pub extern "system" fn Java_com_megaboomblaster_visualizer_render_RustBridge_create(
    _: *mut JNIEnv,
    _: jclass,
) -> jlong {
    boom_core::boom_create() as usize as jlong
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_megaboomblaster_visualizer_render_RustBridge_destroy(
    _: *mut JNIEnv,
    _: jclass,
    handle: jlong,
) {
    boom_core::boom_destroy(state(handle));
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_megaboomblaster_visualizer_render_RustBridge_buffer(
    env: *mut JNIEnv,
    _: jclass,
    handle: jlong,
) -> jobject {
    if handle == 0 {
        return ptr::null_mut();
    }
    ((**env).NewDirectByteBuffer.unwrap())(
        env,
        boom_core::boom_buffer(state(handle)) as *mut c_void,
        (boom_core::boom_capacity() * size_of::<f32>()) as jlong,
    )
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_megaboomblaster_visualizer_render_RustBridge_frame(
    env: *mut JNIEnv,
    _: jclass,
    handle: jlong,
    input: jfloatArray,
    dt: jfloat,
) -> jint {
    const LEN: usize = boom_core::FRAME_PACKET_LEN;
    if handle == 0
        || input.is_null()
        || ((**env).GetArrayLength.unwrap())(env, input) != LEN as jint
    {
        return 0;
    }
    let mut packet = [0f32; LEN];
    ((**env).GetFloatArrayRegion.unwrap())(env, input, 0, LEN as jint, packet.as_mut_ptr());
    if ((**env).ExceptionCheck.unwrap())(env) != 0 {
        return 0;
    }
    boom_core::boom_frame(state(handle), packet.as_ptr(), dt)
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_megaboomblaster_visualizer_render_RustBridge_text(
    env: *mut JNIEnv,
    _: jclass,
    handle: jlong,
    title: jstring,
    caption: jstring,
) {
    if handle == 0 || title.is_null() || caption.is_null() {
        return;
    }
    let jni = &**env;
    let a = (jni.GetStringChars.unwrap())(env, title, ptr::null_mut());
    if a.is_null() {
        return;
    }
    let b = (jni.GetStringChars.unwrap())(env, caption, ptr::null_mut());
    if !b.is_null() {
        boom_core::boom_set_text(
            state(handle),
            a,
            (jni.GetStringLength.unwrap())(env, title) as usize,
            b,
            (jni.GetStringLength.unwrap())(env, caption) as usize,
        );
        (jni.ReleaseStringChars.unwrap())(env, caption, b);
    }
    (jni.ReleaseStringChars.unwrap())(env, title, a);
}
