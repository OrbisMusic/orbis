use super::*;
use rtrb::RingBuffer;

#[test]
fn dop_markers_alternate_across_odd_underruns_and_stale_packer_markers() {
    let (mut prod, consumer) = RingBuffer::<super::super::HalWordFrame>::new(16);
    let mut ctx = IoProcContext {
        consumer,
        active_gen: Arc::new(AtomicU32::new(1)),
        playing: Arc::new(AtomicBool::new(true)),
        dop_mode: true,
        odd_marker: false,
        fmt_kind: HalFormatKind::Int32,
        channels: 2,
        declick: crate::Declick::new(),
    };
    // Packer-side markers are deliberately all EVEN (as after a seek reset); payload must survive.
    let w = (((u32::from(DOP_MARKER_EVEN) << 16) | 0x1234) << 8) as i32;
    let mut out = Vec::new();
    for _ in 0..3 {
        prod.push((1, [w, w])).unwrap();
    }
    for _ in 0..4 {
        out.push(next_word(&mut ctx, 1, true));
    } // 3 real + 1 underrun silence word
    prod.push((0, [w, w])).unwrap(); // stale generation, dropped
    for _ in 0..2 {
        prod.push((1, [w, w])).unwrap();
    }
    for _ in 0..2 {
        out.push(next_word(&mut ctx, 1, true));
    }
    for (i, [l, r]) in out.iter().enumerate() {
        let want = if i % 2 == 0 { DOP_MARKER_EVEN } else { DOP_MARKER_ODD };
        assert_eq!(((*l as u32) >> 24) as u8, want, "word {i}");
        assert_eq!(l, r);
    }
    assert_eq!((out[0][0] as u32 >> 8) & 0xFFFF, 0x1234);
    assert_eq!((out[3][0] as u32 >> 8) & 0xFFFF, 0x6969);
}

#[test]
fn hal_io_proc_writes_silence_for_null_or_empty_buffers() {
    #[repr(C)]
    struct TwoBuffers {
        num_buffers: u32,
        buffers: [AudioBuffer; 2],
    }
    let (mut prod, consumer) = RingBuffer::<super::super::HalWordFrame>::new(8);
    let mut ctx = IoProcContext {
        consumer,
        active_gen: Arc::new(AtomicU32::new(1)),
        playing: Arc::new(AtomicBool::new(true)),
        dop_mode: false,
        odd_marker: false,
        fmt_kind: HalFormatKind::Int32,
        channels: 2,
        declick: crate::Declick::new(),
    };
    for _ in 0..4 {
        prod.push((1, [7, 7])).unwrap();
    }
    let client = std::ptr::addr_of_mut!(ctx).cast::<c_void>();
    let null_buf = || AudioBuffer { num_channels: 2, data_byte_size: 64, data: std::ptr::null_mut() };

    let mut empty = AudioBufferList { num_buffers: 0, buffers: [null_buf()] };
    // SAFETY: `empty` and `ctx` are live locals; the list declares zero buffers.
    let st = unsafe { hal_io_proc(0, std::ptr::null(), std::ptr::null(), std::ptr::null(), &mut empty, std::ptr::null(), client) };
    assert_eq!(st, 0);

    let mut sentinel = [0xAA_u8; 16];
    let mut list = TwoBuffers { num_buffers: 2, buffers: [null_buf(), AudioBuffer { num_channels: 2, data_byte_size: 0, data: sentinel.as_mut_ptr().cast() }] };
    let out = std::ptr::addr_of_mut!(list).cast::<AudioBufferList>();
    // SAFETY: `TwoBuffers` has the `AudioBufferList` layout with two entries; the second points at `sentinel`.
    let st = unsafe { hal_io_proc(0, std::ptr::null(), std::ptr::null(), std::ptr::null(), out, std::ptr::null(), client) };
    assert_eq!(st, 0);
    assert_eq!(sentinel, [0xAA; 16], "an empty buffer must not be written");
    assert_eq!(ctx.consumer.slots(), 4, "no frame may be consumed when nothing can be written");
}
