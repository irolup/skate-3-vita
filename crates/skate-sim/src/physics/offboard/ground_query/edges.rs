use skate_core::madd::Madd as _;
use super::{Bounds, EdgeBody, PrimaryEdges, Scene, Segment, transform};
use skate_core::math::Vector3;
use skate_core::player::offboard::ground_query::{Edge, EdgeSearch, Frame};
fn append(output: &mut Vec<Edge>, segments: impl IntoIterator<Item = Segment>, frame: Frame, query: Bounds) {
    for segment in segments {
        if output.len() == 40 {
            break;
        }
        if transform::overlaps(transform::bounds(frame, segment.local_bounds), query) {
            output.push(Edge {
                start: transform::point(frame, segment.edge.start),
                end: transform::point(frame, segment.edge.end),
            });
        }
    }
}
fn body(output: &mut Vec<Edge>, body: &EdgeBody<'_>, query: Bounds) {
    if transform::overlaps(
        transform::bounds(body.local_to_world, body.local_bounds),
        query,
    ) {
        append(output, body.segments.iter().copied(), body.local_to_world, query);
    }
}
pub(super) fn candidates(scene: &Scene<'_>, search: &EdgeSearch) -> Vec<Edge> {
    let query = Bounds {
        min: search.min,
        max: search.max,
    };
    let mut output = Vec::with_capacity(40);
    append(&mut output, scene.static_edges.iter().copied(), Frame::IDENTITY, query);
    append(&mut output, scene.static_metadata.iter().map(|s| Segment { edge: Edge { start: s.start, end: s.end }, local_bounds: Bounds { min: s.local_bounds.min, max: s.local_bounds.max } }), Frame::IDENTITY, query);
    if let Some(rails) = &scene.rails {
        let v = |p: Vector3| [p.x, p.y, p.z];
        let edge = |(a, b): ([f32; 3], [f32; 3])| Edge { start: Vector3::new(a[0], a[1], a[2]), end: Vector3::new(b[0], b[1], b[2]) };
        output.extend(rails.beyond_map(v(query.min), v(query.max), 40 - output.len()).into_iter().map(edge));
    }
    match &scene.primary_edges {
        PrimaryEdges::Normal { dynamic, vehicles } => {
            let center = transform::scale(transform::add(query.min, query.max), 0.5);
            for provider in [*dynamic, *vehicles] {
                for entry in provider {
                    let d = transform::sub(entry.local_to_world.position, center);
                    let squared = d.z.madd(d.z, d.y.madd(d.y, d.x * d.x));
                    if squared >= 225. {
                        continue;
                    }
                    //82C4C4E0 checks individual segment bounds, no asset bound gate.
                    append(&mut output, entry.segments.iter().copied(), entry.local_to_world, query);
                    if output.len() == 40 {
                        break;
                    }
                }
            }
        }
        PrimaryEdges::Alternate(records) => {
            for record in *records {
                if !record.enabled {
                    continue;
                }
                let choice = usize::from(search.context.selection_flags_2948 & 2 != 0);
                if let Some((entry, group)) = record.choices[choice] {
                    if transform::matches(search.context.matching_id_2952, group) {
                        body(&mut output, entry, query);
                    }
                }
            }
        }
    }
    let mut ordered: Vec<_> = scene.indexed_edges.iter().collect();
    ordered.sort_by_key(|entry| entry.id);
    for entry in ordered {
        if !entry.disabled {
            body(&mut output, entry.body, query);
        }
    }
    output
}
