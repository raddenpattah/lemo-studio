use serde::{Deserialize, Serialize};

const MAX_PHOTOS: usize = 64;
const MAX_ELEMENTS_PER_SCENE: u16 = 64;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelineRequest {
    pub duration_seconds: f64,
    pub fps: u16,
    pub photos: Vec<TimelinePhoto>,
    #[serde(default)]
    pub manual_scene_frames: Vec<Option<u32>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelinePhoto {
    pub id: String,
    pub order: u16,
    pub visual_element_count: u16,
    pub complexity: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmartTimeline {
    pub fps: u16,
    pub total_frames: u32,
    pub duration_seconds: f64,
    pub scenes: Vec<SceneTimeline>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SceneTimeline {
    pub photo_id: String,
    pub order: u16,
    pub start_frame: u32,
    pub end_frame: u32,
    pub duration_frames: u32,
    pub duration_seconds: f64,
    pub animation_in_frames: u32,
    pub hold_frames: u32,
    pub animation_out_frames: u32,
    pub transition_frames: u32,
    pub elements: Vec<ElementTimeline>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ElementTimeline {
    pub id: String,
    pub kind: String,
    pub start_frame: u32,
    pub end_frame: u32,
}

pub fn sequence(request: &TimelineRequest) -> Result<SmartTimeline, String> {
    validate_request(request)?;
    let total_frames = (request.duration_seconds * f64::from(request.fps)).round() as u32;
    let mut ordered = request
        .photos
        .iter()
        .enumerate()
        .map(|(index, photo)| {
            (
                photo.clone(),
                request.manual_scene_frames.get(index).copied().flatten(),
            )
        })
        .collect::<Vec<_>>();
    ordered.sort_by_key(|(photo, _)| photo.order);
    let photos = ordered
        .iter()
        .map(|(photo, _)| photo.clone())
        .collect::<Vec<_>>();
    let manual_frames = ordered
        .iter()
        .map(|(_, frames)| *frames)
        .collect::<Vec<_>>();
    let durations = allocate_durations(total_frames, &photos, &manual_frames)?;

    let mut scenes = Vec::with_capacity(photos.len());
    let mut cursor = 0u32;
    for (index, (photo, duration_frames)) in photos.iter().zip(durations).enumerate() {
        let (animation_in_frames, hold_frames, animation_out_frames) =
            animation_phases(duration_frames, request.fps, photo);
        if u32::from(photo.visual_element_count) > hold_frames {
            return Err(format!(
                "Scene {} has more visual elements than available non-overlapping entrance frames; increase duration or reduce elements.",
                photo.id
            ));
        }
        let transition_frames = if index + 1 < photos.len() {
            animation_out_frames.min((f64::from(request.fps) * 0.25).round() as u32)
        } else {
            0
        };
        let elements =
            stagger_elements(photo, cursor, animation_in_frames, hold_frames, request.fps);
        let end_frame = cursor + duration_frames;
        scenes.push(SceneTimeline {
            photo_id: photo.id.clone(),
            order: photo.order,
            start_frame: cursor,
            end_frame,
            duration_frames,
            duration_seconds: f64::from(duration_frames) / f64::from(request.fps),
            animation_in_frames,
            hold_frames,
            animation_out_frames,
            transition_frames,
            elements,
        });
        cursor = end_frame;
    }

    if cursor != total_frames {
        return Err(
            "Timeline allocation did not exactly fill the requested frame range.".to_string(),
        );
    }
    Ok(SmartTimeline {
        fps: request.fps,
        total_frames,
        duration_seconds: f64::from(total_frames) / f64::from(request.fps),
        scenes,
    })
}

fn validate_request(request: &TimelineRequest) -> Result<(), String> {
    if !request.duration_seconds.is_finite()
        || request.duration_seconds <= 0.0
        || request.duration_seconds > 600.0
    {
        return Err(
            "Video duration must be greater than 0 and no longer than 600 seconds.".to_string(),
        );
    }
    if !(1..=120).contains(&request.fps) {
        return Err("Timeline FPS must be between 1 and 120.".to_string());
    }
    let frame_count = request.duration_seconds * f64::from(request.fps);
    if (frame_count - frame_count.round()).abs() > 0.001 || frame_count.round() < 1.0 {
        return Err(
            "Video duration must resolve to a whole number of frames at the selected FPS."
                .to_string(),
        );
    }
    if request.photos.is_empty() || request.photos.len() > MAX_PHOTOS {
        return Err("Timeline requires between one and 64 photo scenes.".to_string());
    }
    if !request.manual_scene_frames.is_empty()
        && request.manual_scene_frames.len() != request.photos.len()
    {
        return Err("Manual scene durations must match the photo scene count.".to_string());
    }
    let mut ids = Vec::with_capacity(request.photos.len());
    let mut orders = Vec::with_capacity(request.photos.len());
    for photo in &request.photos {
        if photo.id.trim().is_empty() || photo.id.chars().count() > 80 {
            return Err(
                "Each photo scene needs a non-empty ID of at most 80 characters.".to_string(),
            );
        }
        if photo.visual_element_count > MAX_ELEMENTS_PER_SCENE {
            return Err("A scene may contain at most 64 visual elements.".to_string());
        }
        if !["low", "medium", "high"].contains(&photo.complexity.as_str()) {
            return Err("Animation complexity must be low, medium, or high.".to_string());
        }
        ids.push(photo.id.as_str());
        orders.push(photo.order);
    }
    ids.sort_unstable();
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("Photo scene IDs must be unique.".to_string());
    }
    orders.sort_unstable();
    if orders
        .iter()
        .enumerate()
        .any(|(index, order)| usize::from(*order) != index)
    {
        return Err(
            "Photo scene order values must be unique and contiguous from zero.".to_string(),
        );
    }
    Ok(())
}

fn allocate_durations(
    total_frames: u32,
    photos: &[TimelinePhoto],
    manual_frames: &[Option<u32>],
) -> Result<Vec<u32>, String> {
    let mut durations = vec![0; photos.len()];
    let mut remaining = Vec::new();
    let mut fixed_total = 0u32;
    for index in 0..photos.len() {
        match manual_frames.get(index).copied().flatten() {
            Some(frames) if frames > 0 => {
                fixed_total = fixed_total
                    .checked_add(frames)
                    .ok_or_else(|| "Manual timeline durations overflow.".to_string())?;
                durations[index] = frames;
            }
            Some(_) => {
                return Err("A manual scene duration must be at least one frame.".to_string());
            }
            None => remaining.push(index),
        }
    }
    if fixed_total > total_frames {
        return Err("Manual scene durations exceed the requested video duration.".to_string());
    }
    if remaining.is_empty() {
        if fixed_total != total_frames {
            return Err(
                "Manual scene durations must exactly equal the video duration.".to_string(),
            );
        }
        return Ok(durations);
    }
    let remaining_frames = total_frames - fixed_total;
    if remaining_frames < remaining.len() as u32 {
        return Err(
            "Not enough frames remain to give every automatic scene at least one frame."
                .to_string(),
        );
    }
    let weights = remaining
        .iter()
        .map(|index| scene_weight(&photos[*index]))
        .collect::<Vec<_>>();
    let minimums = vec![1u32; remaining.len()];
    let allocations = weighted_allocate(remaining_frames, &weights, &minimums)?;
    for (index, frames) in remaining.into_iter().zip(allocations) {
        durations[index] = frames;
    }
    Ok(durations)
}

fn weighted_allocate(total: u32, weights: &[f64], minimums: &[u32]) -> Result<Vec<u32>, String> {
    if weights.is_empty() || weights.len() != minimums.len() {
        return Err("Timeline allocation inputs do not match.".to_string());
    }
    let minimum_total = minimums
        .iter()
        .try_fold(0u32, |sum, value| sum.checked_add(*value))
        .ok_or_else(|| "Timeline allocation overflowed.".to_string())?;
    if total < minimum_total
        || weights
            .iter()
            .any(|weight| !weight.is_finite() || *weight <= 0.0)
    {
        return Err("Not enough frames or invalid weights to allocate the timeline.".to_string());
    }
    let remaining = total - minimum_total;
    let weight_total = weights.iter().sum::<f64>();
    let mut result = minimums.to_vec();
    let mut fractions = Vec::with_capacity(weights.len());
    let mut allocated = 0u32;
    for (index, weight) in weights.iter().enumerate() {
        let exact = f64::from(remaining) * weight / weight_total;
        let whole = exact.floor() as u32;
        result[index] += whole;
        allocated += whole;
        fractions.push((index, exact - f64::from(whole)));
    }
    fractions.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    for (index, _) in fractions.into_iter().take((remaining - allocated) as usize) {
        result[index] += 1;
    }
    Ok(result)
}

fn scene_weight(photo: &TimelinePhoto) -> f64 {
    let complexity = match photo.complexity.as_str() {
        "low" => 0.9,
        "medium" => 1.0,
        "high" => 1.18,
        _ => 1.0,
    };
    complexity * (1.0 + f64::from(photo.visual_element_count).min(16.0) * 0.035)
}

fn animation_phases(duration: u32, fps: u16, photo: &TimelinePhoto) -> (u32, u32, u32) {
    if duration < 2 {
        return (0, duration, 0);
    }
    let complexity_bonus = match photo.complexity.as_str() {
        "low" => 0.0,
        "medium" => 0.05,
        "high" => 0.12,
        _ => 0.0,
    };
    let desired_in = (f64::from(fps) * (0.25 + complexity_bonus)
        + f64::from(photo.visual_element_count.min(8)) * 0.15)
        .round()
        .max(1.0) as u32;
    let animation_in = desired_in.min((duration - 1) / 3).max(1);
    let desired_out = (f64::from(fps) * 0.25).round().max(1.0) as u32;
    let max_out = duration.saturating_sub(animation_in + 1);
    let animation_out = desired_out.min(max_out);
    let hold = duration - animation_in - animation_out;
    (animation_in, hold, animation_out)
}

fn stagger_elements(
    photo: &TimelinePhoto,
    scene_start: u32,
    animation_in: u32,
    hold: u32,
    fps: u16,
) -> Vec<ElementTimeline> {
    let count = u32::from(photo.visual_element_count);
    if count == 0 {
        return Vec::new();
    }
    let max_animation = (f64::from(fps) * 0.2).round().max(1.0) as u32;
    (0..count)
        .map(|index| {
            let slot_start = index * hold / count;
            let next_slot = (index + 1) * hold / count;
            let slot_duration = next_slot - slot_start;
            let start_frame = scene_start + animation_in + slot_start;
            let end_frame = start_frame + max_animation.min(slot_duration);
            ElementTimeline {
                id: format!("{}-element-{}", photo.id, index + 1),
                kind: if index % 2 == 0 { "text" } else { "callout" }.to_string(),
                start_frame,
                end_frame,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{TimelinePhoto, TimelineRequest, sequence};

    fn photos(count: usize, elements: u16) -> Vec<TimelinePhoto> {
        (0..count)
            .map(|index| TimelinePhoto {
                id: format!("photo-{}", index + 1),
                order: index as u16,
                visual_element_count: elements,
                complexity: if index % 2 == 0 {
                    "low".to_string()
                } else {
                    "high".to_string()
                },
            })
            .collect()
    }

    fn request(seconds: f64, count: usize, elements: u16) -> TimelineRequest {
        TimelineRequest {
            duration_seconds: seconds,
            fps: 24,
            photos: photos(count, elements),
            manual_scene_frames: Vec::new(),
        }
    }

    fn assert_timeline_is_valid(timeline: &super::SmartTimeline, seconds: u32) {
        assert_eq!(timeline.total_frames, seconds * u32::from(timeline.fps));
        assert_eq!(timeline.duration_seconds, f64::from(seconds));
        assert_eq!(
            timeline
                .scenes
                .iter()
                .map(|scene| scene.duration_frames)
                .sum::<u32>(),
            timeline.total_frames
        );
        let mut cursor = 0;
        for scene in &timeline.scenes {
            assert_eq!(scene.start_frame, cursor);
            assert_eq!(scene.end_frame - scene.start_frame, scene.duration_frames);
            assert_eq!(
                scene.animation_in_frames + scene.hold_frames + scene.animation_out_frames,
                scene.duration_frames
            );
            assert!(scene.transition_frames <= scene.animation_out_frames);
            for element in &scene.elements {
                assert!(element.start_frame >= scene.start_frame + scene.animation_in_frames);
                assert!(element.end_frame <= scene.end_frame - scene.animation_out_frames);
                assert!(element.start_frame < element.end_frame);
            }
            for pair in scene.elements.windows(2) {
                assert!(pair[0].end_frame <= pair[1].start_frame);
            }
            cursor = scene.end_frame;
        }
        assert_eq!(cursor, timeline.total_frames);
    }

    #[test]
    fn distributes_requested_duration_across_one_two_four_and_eight_photos() {
        for seconds in [15.0, 30.0, 60.0] {
            for count in [1, 2, 4, 8] {
                let result = sequence(&request(seconds, count, 3)).expect("build timeline");
                assert_eq!(result.scenes.len(), count);
                assert_timeline_is_valid(&result, seconds as u32);
            }
        }
    }

    #[test]
    fn sequence_is_deterministic_and_adapts_to_elements_and_complexity() {
        let request = request(30.0, 4, 5);
        let first = sequence(&request).expect("build first timeline");
        let second = sequence(&request).expect("build second timeline");
        assert_eq!(first, second);
        assert_ne!(
            first.scenes[0].duration_frames,
            first.scenes[1].duration_frames
        );
    }

    #[test]
    fn photo_order_changes_scene_order_without_losing_ids() {
        let mut request = request(15.0, 4, 2);
        request.photos.swap(0, 3);
        for (index, photo) in request.photos.iter_mut().enumerate() {
            photo.order = index as u16;
        }
        let result = sequence(&request).expect("build reordered timeline");
        assert_eq!(result.scenes[0].photo_id, "photo-4");
        assert_eq!(result.scenes[3].photo_id, "photo-1");
    }

    #[test]
    fn manual_scene_duration_rebalances_automatic_scenes_and_keeps_total() {
        let mut request = request(15.0, 4, 2);
        request.manual_scene_frames = vec![Some(120), None, None, None];
        let result = sequence(&request).expect("build manually adjusted timeline");
        assert_eq!(result.scenes[0].duration_frames, 120);
        assert_timeline_is_valid(&result, 15);
    }

    #[test]
    fn short_timeline_works_when_each_scene_has_enough_frames() {
        let result = sequence(&request(1.0, 4, 1)).expect("build short timeline");
        assert_timeline_is_valid(&result, 1);
    }

    #[test]
    fn rejects_impossible_staggering_and_invalid_requests() {
        let error = sequence(&request(1.0, 8, 2)).unwrap_err();
        assert!(error.contains("more visual elements"));

        let mut invalid = request(15.0, 2, 1);
        invalid.photos[1].id = invalid.photos[0].id.clone();
        assert!(sequence(&invalid).unwrap_err().contains("unique"));

        let mut invalid = request(15.0, 2, 1);
        invalid.manual_scene_frames = vec![Some(400), None];
        assert!(sequence(&invalid).unwrap_err().contains("exceed"));
    }
}
