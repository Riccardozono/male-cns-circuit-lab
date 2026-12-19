//! Float64 neural propagation for V2 and V3. Orders, weights, gain groups and
//! recurrence follow the reference dense-neural.js implementation.
pub struct Dense<'a> {
    pub from: &'a [u32],
    pub to: &'a [u32],
    pub weights: &'a [f64],
    pub groups: Option<&'a [u8]>,
    pub gains: Option<&'a [f32]>,
}
impl Dense<'_> {
    pub fn propagate(
        self,
        mut activity: Vec<f64>,
        injection: &[f64],
        iterations: u32,
        edges_enabled: bool,
    ) -> [Vec<f64>; 3] {
        let Self {
            from,
            to,
            weights,
            groups,
            gains,
        } = self;
        let n = activity.len();
        let source_gain = if let (Some(gains), Some(groups)) = (gains, groups) {
            groups
                .iter()
                .map(|&group| f64::from(gains[group as usize]))
                .collect::<Vec<_>>()
        } else {
            vec![1.0; n]
        };
        let mut next = vec![0.0; n];
        let mut sum = vec![0.0; n];
        for _ in 0..iterations {
            sum.copy_from_slice(injection);
            if edges_enabled {
                for ((&a, &b), &weight) in from.iter().zip(to).zip(weights) {
                    let a = a as usize;
                    sum[b as usize] += (0.9 * weight) * activity[a] * source_gain[a];
                }
            }
            for ((out, &current), &input) in next.iter_mut().zip(&activity).zip(&sum) {
                *out = 0.45 * current + 0.55 * input.tanh();
            }
            std::mem::swap(&mut activity, &mut next);
        }
        [activity, next, sum]
    }
}
fn mark(index: usize, markers: &mut [bool], touched: &mut Vec<usize>) {
    if !markers[index] {
        markers[index] = true;
        touched.push(index);
    }
}

fn bucket(value: f32) -> usize {
    (f64::from(value).abs() * 255.0).floor().min(255.0) as usize
}

fn select(
    budget: usize,
    candidates: &[u32],
    next: &mut [f32],
    core: &[u8],
    outputs: &[u8],
    marks: &mut [bool],
    active: &mut Vec<u32>,
) {
    active.clear();
    if candidates.len() <= budget {
        active.extend_from_slice(candidates);
        return;
    }
    for &node in candidates {
        if active.len() == budget {
            break;
        }
        if outputs[node as usize] != 0 {
            active.push(node);
            marks[node as usize] = true;
        }
    }
    for core_group in [true, false] {
        let capacity = budget - active.len();
        if capacity == 0 {
            break;
        }
        let mut bins = [0; 256];
        let mut total = 0;
        for &node in candidates {
            let i = node as usize;
            if !marks[i] && (core[i] != 0) == core_group {
                bins[bucket(next[i])] += 1;
                total += 1;
            }
        }
        if total == 0 {
            continue;
        }
        let (mut cutoff, mut left_at_cutoff) = (0, capacity);
        if total > capacity {
            cutoff = 255;
            while cutoff > 0 && bins[cutoff] <= left_at_cutoff {
                left_at_cutoff -= bins[cutoff];
                cutoff -= 1;
            }
        }
        for &node in candidates {
            if active.len() == budget {
                break;
            }
            let i = node as usize;
            if marks[i] || (core[i] != 0) != core_group {
                continue;
            }
            let strength = bucket(next[i]);
            if total <= capacity || strength > cutoff || (strength == cutoff && left_at_cutoff > 0)
            {
                if strength == cutoff && total > capacity {
                    left_at_cutoff -= 1;
                }
                active.push(node);
                marks[i] = true;
            }
        }
    }
    for &node in candidates {
        let i = node as usize;
        if marks[i] {
            marks[i] = false;
        } else {
            next[i] = 0.0;
        }
    }
}

/// Sparse V4/V5 propagation. Sum and activation values retain the reference
/// Float32 storage boundaries and Float64 intermediates.
pub struct Sparse<'a> {
    pub offsets: &'a [u32],
    pub targets: &'a [u32],
    pub weights: &'a [f32],
    pub inputs: &'a [u32],
    pub core: &'a [u8],
    pub outputs: &'a [u8],
    pub groups: Option<&'a [u8]>,
    pub gains: Option<&'a [f32]>,
    pub threshold: f64,
    pub minimum: f64,
    pub budget: usize,
}
pub struct SparseState {
    pub activity: Vec<f32>,
    pub next: Vec<f32>,
    pub active: Vec<u32>,
}
pub struct Counts {
    pub touched: usize,
    pub core_count: usize,
    pub peak: usize,
}
impl Sparse<'_> {
    pub fn propagate(
        self,
        state: &mut SparseState,
        drive: &[f32],
        iterations: u32,
        edges_enabled: bool,
    ) -> Counts {
        let Self {
            offsets,
            targets,
            weights,
            inputs,
            core,
            outputs,
            groups,
            gains,
            threshold,
            minimum,
            budget,
        } = self;
        let SparseState {
            activity,
            next,
            active,
        } = state;
        let gain = |source| match (gains, groups) {
            (Some(gains), Some(groups)) => f64::from(gains[groups[source] as usize]),
            _ => 1.0,
        };
        let n = activity.len();
        let mut sum = vec![0.0f32; n];
        let mut marked = vec![false; n];
        let mut touched = Vec::new();
        let mut candidates = Vec::new();
        let mut peak = 0;
        let mut core_count = 0;
        for _ in 0..iterations {
            touched.clear();
            candidates.clear();
            for (&index, &value) in inputs.iter().zip(drive) {
                if f64::from(value).abs() >= minimum {
                    let i = index as usize;
                    mark(i, &mut marked, &mut touched);
                    sum[i] += value;
                }
            }
            for &source in active.iter() {
                let i = source as usize;
                let value = f64::from(activity[i]);
                mark(i, &mut marked, &mut touched);
                if !edges_enabled || value.abs() < threshold {
                    continue;
                }
                let source_gain = gain(i);
                let range = offsets[i] as usize..offsets[i + 1] as usize;
                for (&weight, &target) in weights[range.clone()].iter().zip(&targets[range]) {
                    let contribution = 0.9 * f64::from(weight) * value * source_gain;
                    if contribution.abs() < minimum {
                        continue;
                    }
                    let j = target as usize;
                    mark(j, &mut marked, &mut touched);
                    sum[j] = (f64::from(sum[j]) + contribution) as f32;
                }
            }
            core_count = 0;
            for &index in &touched {
                let value = 0.45 * f64::from(activity[index]) + 0.55 * f64::from(sum[index]).tanh();
                sum[index] = 0.0;
                marked[index] = false;
                next[index] = if value.abs() >= threshold {
                    candidates.push(index as u32);
                    core_count += usize::from(core[index]);
                    value as f32
                } else {
                    0.0
                };
            }
            select(
                budget.min(n),
                &candidates,
                next,
                core,
                outputs,
                &mut marked,
                active,
            );
            peak = peak.max(active.len());
            std::mem::swap(activity, next);
        }
        Counts {
            touched: touched.len(),
            core_count,
            peak,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn propagation_preserves_gains_and_recurrence() {
        let dense = Dense {
            from: &[0],
            to: &[1],
            weights: &[1.],
            groups: Some(&[0, 0]),
            gains: Some(&[0.5]),
        };
        let [values, previous, sum] = dense.propagate(vec![1., 0.], &[0., 0.], 1, true);
        assert_eq!(previous, [1., 0.]);
        assert_eq!(sum, [0., 0.45]);
        assert_eq!(values, [0.45, 0.55 * 0.45_f64.tanh()]);
        let sparse = Sparse {
            offsets: &[0, 1, 1],
            targets: &[1],
            weights: &[1.],
            inputs: &[],
            core: &[1, 0],
            outputs: &[0, 1],
            groups: Some(&[0, 0]),
            gains: Some(&[0.5]),
            threshold: 0.0005,
            minimum: 0.0000005,
            budget: 2,
        };
        let mut state = SparseState {
            activity: vec![1., 0.],
            next: vec![0., 0.],
            active: vec![0],
        };
        let stats = sparse.propagate(&mut state, &[], 1, true);
        assert_eq!((stats.touched, stats.core_count, stats.peak), (2, 1, 2));
        assert_eq!(state.next, [1., 0.]);
        for (v, w) in state.activity.iter().zip(values) {
            assert!((f64::from(*v) - w).abs() < 1e-7);
        }
    }

    #[test]
    fn budget_keeps_output_then_strongest_core_over_two_steps() {
        let solver = Sparse {
            offsets: &[0; 5],
            targets: &[],
            weights: &[],
            inputs: &[0, 1, 2, 3],
            core: &[0, 1, 1, 0],
            outputs: &[0, 0, 0, 1],
            groups: None,
            gains: None,
            threshold: 0.0005,
            minimum: 0.0000005,
            budget: 2,
        };
        let mut state = SparseState {
            activity: vec![0.; 4],
            next: vec![0.; 4],
            active: vec![],
        };
        let stats = solver.propagate(&mut state, &[1., 0.15, -0.75, 0.01], 2, true);
        assert_eq!(state.active, [3, 2]);
        assert_eq!((stats.touched, stats.core_count, stats.peak), (4, 2, 2));
        assert_eq!(&state.activity[..2], &[0., 0.]);
        assert!(state.activity[2] < state.next[2] && state.activity[3] > state.next[3]);
    }
}
