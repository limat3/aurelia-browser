#[cfg(windows)]
mod windows;

pub(crate) const STEP: f32 = 0.02;

pub(crate) fn turn(steps: i32) -> Option<u8> {
    #[cfg(windows)]
    return windows::turn(steps)
        .inspect_err(|why| log::warn!("the PC's volume didn't change: {why}"))
        .ok();
    #[cfg(not(windows))]
    {
        let _ = steps;
        None
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn stepped(level: f32, steps: i32) -> f32 {
    let notches = (level / STEP).round() as i32 + steps;
    (notches as f32 * STEP).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_notch_moves_the_volume_two_percent_and_stops_at_the_ends() {
        let percent = |level: f32| (level * 100.0).round() as i32;
        assert_eq!(percent(stepped(0.5, 1)), 52);
        assert_eq!(percent(stepped(0.5, -3)), 44);
        assert_eq!(percent(stepped(0.99, 4)), 100);
        assert_eq!(percent(stepped(0.01, -4)), 0);
    }
}
