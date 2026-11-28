use super::*;
use std::time::Duration;

#[test]
fn expand_collapse_and_midflight_reversal_stay_continuous() {
    let mut st = OutputPickerState::new();
    assert_eq!(st.step(), (0.0, false));
    st.set_open(true, Some(vec![AudioTargetInfo::default()]));
    let (mid, animating) = st.eval_at(st.started_at + Duration::from_millis(80));
    assert!(animating && mid > 0.2 && mid < 0.99);
    st.started_at -= Duration::from_millis(80);
    st.set_open(false, None);
    assert!(st.from > 0.2 && st.from < 0.99);
    assert_eq!(
        st.eval_at(st.started_at + Duration::from_millis(300)),
        (0.0, false)
    );
    assert_eq!(device_icon("AirPods Pro"), "headphones");
    assert_eq!(device_icon("Studio Display"), "monitor");
    assert_eq!(device_icon("MacBook Air Speakers"), "speaker");
}
