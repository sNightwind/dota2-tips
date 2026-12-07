use crate::config::Attention;
use crate::model::ItemSlot;
use std::collections::HashSet;

/// 一声短提示。同一帧里每类最多一次，顺序是拉野、神符、道具就绪。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Stack,
    Power,
    ItemReady,
}

/// 已经见过的平静状态。只有从平静跨进预警才出声，避免刚连上对局时补响。
#[derive(Debug, Clone, Default)]
pub struct AttentionWatch {
    seeded: bool,
    power_armed: bool,
    stack_open_armed: bool,
    armed_items: HashSet<ItemSlot>,
}

impl AttentionWatch {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// 一帧里和提示音有关的事实。道具元组的布尔值表示该槽已经就绪。
#[derive(Debug, Clone)]
pub struct AttentionSample {
    pub in_match: bool,
    pub paused: bool,
    pub power_urgent: bool,
    pub stack_inside: bool,
    pub items: Vec<(ItemSlot, bool)>,
}

/// 推进观察状态，并返回这一帧该响的提示。
/// 总开关或分类开关关掉时仍然消费边沿，避免之后打开开关时把刚才的事件补响一遍。
/// 暂停和对局外不推进，暂停期间积下的变化会在恢复后按真实边沿响一次。
pub fn poll_cues(
    watch: &mut AttentionWatch,
    sample: &AttentionSample,
    prefs: &Attention,
) -> Vec<Cue> {
    if !sample.in_match {
        watch.reset();
        return Vec::new();
    }
    if sample.paused {
        return Vec::new();
    }
    if !watch.seeded {
        watch.seeded = true;
        watch.power_armed = !sample.power_urgent;
        watch.stack_open_armed = !sample.stack_inside;
        watch.armed_items = sample
            .items
            .iter()
            .filter(|(_, ready)| !*ready)
            .map(|(slot, _)| *slot)
            .collect();
        return Vec::new();
    }

    let power_edge = if sample.power_urgent {
        let edge = watch.power_armed;
        watch.power_armed = false;
        edge
    } else {
        watch.power_armed = true;
        false
    };

    let stack_edge = if sample.stack_inside {
        let edge = watch.stack_open_armed;
        watch.stack_open_armed = false;
        edge
    } else {
        watch.stack_open_armed = true;
        false
    };

    let mut present = HashSet::new();
    let mut item_edge = false;
    for (slot, ready) in &sample.items {
        present.insert(*slot);
        if *ready {
            if watch.armed_items.remove(slot) {
                item_edge = true;
            }
        } else {
            watch.armed_items.insert(*slot);
        }
    }
    watch.armed_items.retain(|slot| present.contains(slot));

    if !prefs.sound_enabled {
        return Vec::new();
    }
    let mut cues = Vec::new();
    if stack_edge && prefs.sound_stack {
        cues.push(Cue::Stack);
    }
    if power_edge && prefs.sound_power {
        cues.push(Cue::Power);
    }
    if item_edge && prefs.sound_items {
        cues.push(Cue::ItemReady);
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs() -> Attention {
        Attention {
            sound_enabled: true,
            ..Attention::default()
        }
    }

    fn live(power_urgent: bool, stack_inside: bool, items: &[(ItemSlot, bool)]) -> AttentionSample {
        AttentionSample {
            in_match: true,
            paused: false,
            power_urgent,
            stack_inside,
            items: items.to_vec(),
        }
    }

    #[test]
    fn first_sight_of_an_ongoing_event_stays_silent() {
        let mut watch = AttentionWatch::default();
        let cues = poll_cues(
            &mut watch,
            &live(true, true, &[(ItemSlot::Slot0, true)]),
            &prefs(),
        );
        assert!(cues.is_empty());
        let again = poll_cues(
            &mut watch,
            &live(true, true, &[(ItemSlot::Slot0, true)]),
            &prefs(),
        );
        assert!(again.is_empty());
    }

    #[test]
    fn power_stack_and_item_cue_on_the_rising_edge_only() {
        let mut watch = AttentionWatch::default();
        assert!(
            poll_cues(
                &mut watch,
                &live(false, false, &[(ItemSlot::Teleport, false)]),
                &prefs()
            )
            .is_empty()
        );

        assert_eq!(
            poll_cues(
                &mut watch,
                &live(
                    true,
                    true,
                    &[(ItemSlot::Teleport, true), (ItemSlot::Slot1, true)]
                ),
                &prefs()
            ),
            vec![Cue::Stack, Cue::Power, Cue::ItemReady]
        );
        assert!(
            poll_cues(
                &mut watch,
                &live(true, true, &[(ItemSlot::Teleport, true)]),
                &prefs()
            )
            .is_empty()
        );

        assert!(
            poll_cues(
                &mut watch,
                &live(false, false, &[(ItemSlot::Teleport, false)]),
                &prefs()
            )
            .is_empty()
        );
        assert_eq!(
            poll_cues(
                &mut watch,
                &live(true, false, &[(ItemSlot::Teleport, true)]),
                &prefs()
            ),
            vec![Cue::Power, Cue::ItemReady]
        );
    }

    #[test]
    fn disabled_master_consumes_the_edge() {
        let mut watch = AttentionWatch::default();
        let mut silent = prefs();
        silent.sound_enabled = false;
        assert!(poll_cues(&mut watch, &live(false, false, &[]), &silent).is_empty());
        assert!(poll_cues(&mut watch, &live(true, true, &[]), &silent).is_empty());
        assert!(poll_cues(&mut watch, &live(true, true, &[]), &prefs()).is_empty());
    }

    #[test]
    fn category_switches_drop_only_their_cue() {
        let mut watch = AttentionWatch::default();
        let mut prefs = prefs();
        prefs.sound_power = false;
        prefs.sound_items = false;
        assert!(
            poll_cues(
                &mut watch,
                &live(false, false, &[(ItemSlot::Slot0, false)]),
                &prefs
            )
            .is_empty()
        );
        assert_eq!(
            poll_cues(
                &mut watch,
                &live(true, true, &[(ItemSlot::Slot0, true)]),
                &prefs
            ),
            vec![Cue::Stack]
        );
    }

    #[test]
    fn pause_holds_the_edge_until_the_clock_resumes() {
        let mut watch = AttentionWatch::default();
        assert!(poll_cues(&mut watch, &live(false, false, &[]), &prefs()).is_empty());
        let paused = AttentionSample {
            paused: true,
            ..live(true, true, &[])
        };
        assert!(poll_cues(&mut watch, &paused, &prefs()).is_empty());
        assert_eq!(
            poll_cues(&mut watch, &live(true, true, &[]), &prefs()),
            vec![Cue::Stack, Cue::Power]
        );
    }

    #[test]
    fn leaving_the_match_rearms_from_scratch() {
        let mut watch = AttentionWatch::default();
        assert!(poll_cues(&mut watch, &live(false, false, &[]), &prefs()).is_empty());
        assert_eq!(
            poll_cues(&mut watch, &live(true, false, &[]), &prefs()),
            vec![Cue::Power]
        );
        let outside = AttentionSample {
            in_match: false,
            ..live(true, true, &[])
        };
        assert!(poll_cues(&mut watch, &outside, &prefs()).is_empty());
        assert!(poll_cues(&mut watch, &live(true, true, &[]), &prefs()).is_empty());
    }
}
