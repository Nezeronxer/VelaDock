pub fn cpu_times() -> Option<(u64, u64)> {
    use windows::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    // Windows includes idle time in the kernel counter.
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

pub fn cpu_load((idle, total): (u64, u64), (prev_idle, prev_total): (u64, u64)) -> Option<f32> {
    let ticks = total.checked_sub(prev_total)?;
    let busy = ticks.checked_sub(idle.checked_sub(prev_idle)?)?;
    (ticks != 0).then(|| 100. * busy as f32 / ticks as f32)
}

#[test]
fn usage_deltas_and_counter_reset() {
    assert_eq!(cpu_load((125, 200), (50, 100)), Some(25.));
    assert_eq!(cpu_load((125, 200), (125, 200)), None);
    assert_eq!(cpu_load((1, 2), (50, 100)), None);
    assert_eq!(cpu_load((50, 200), (50, 100)), Some(100.));
    assert_eq!(cpu_load((150, 200), (50, 100)), Some(0.));
}
