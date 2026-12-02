// set_user_initiated_qos calls pthread_set_qos_class_self_np (a macOS API).
#![allow(unsafe_code)]

/// Runs the calling thread at `QOS_CLASS_USER_INITIATED`: work the user is waiting for (database reads, mod renders), below the UI thread.
#[cfg(target_os = "macos")]
pub fn set_user_initiated_qos() {
    const QOS_CLASS_USER_INITIATED: u32 = 0x19;
    // SAFETY: the signature matches pthread_set_qos_class_self_np in <pthread/qos.h>.
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: takes plain integers, touches only the calling thread's QoS, and a failure is just ignored.
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_user_initiated_qos() {}
