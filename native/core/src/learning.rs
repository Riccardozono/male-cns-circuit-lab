//! Sensor encoding, motor readout and diagonal evolution strategy.
const CHANNELS: usize = 28;
pub fn readout(
    mut features: Vec<f64>,
    weights: &[f64],
    count: u32,
    signal_count: usize,
    offset: usize,
    launch: f64,
) -> Result<([f64; 3], Vec<f64>), &'static str> {
    if count == 0
        || weights
            .len()
            .checked_sub(offset)
            .and_then(|n| n.checked_sub(2))
            .is_none_or(|n| n / 2 < features.len())
    {
        return Err("Pesi motori incompleti");
    }
    for v in &mut features {
        if v.is_nan() {
            *v = 0.;
        }
    }

    let norm = 1. / f64::from(count).sqrt();
    let signal = features
        .iter()
        .take(signal_count)
        .map(|v| v.abs())
        .fold(0., f64::max);
    let mut steering = 0.;
    let mut longitudinal = 0.;
    for (j, value) in features.iter_mut().enumerate() {
        *value = (8. * *value).tanh();
        steering += *value * weights[offset + j * 2] * norm;
        longitudinal += *value * weights[offset + j * 2 + 1] * norm;
    }
    let controls = if signal < 1e-7 {
        [0.; 3]
    } else {
        let steering = (steering + weights[weights.len() - 2]).tanh();
        let longitudinal =
            ((longitudinal + weights[weights.len() - 1]).tanh() + launch).clamp(-1., 1.);
        [steering, longitudinal.max(0.), (-longitudinal).max(0.)]
    };
    Ok((controls, features))
}
pub struct Mapping<'a> {
    pub visual: &'a [u8],
    pub physics: &'a [i8],
    pub road: &'a [i8],
}
impl Mapping<'_> {
    pub fn inputs(
        self,
        weights: &[f64],
        sensors: &[f64],
        mapping: u8,
        physics_gain: f64,
    ) -> Result<Vec<f64>, &'static str> {
        let Self {
            visual,
            physics,
            road,
        } = self;
        if weights.len() < CHANNELS * 2
            || (mapping != 1 && (physics.len() < visual.len() || road.len() < visual.len()))
        {
            return Err("Mappa sensoriale incompleta");
        }
        let term = |channel: usize| -> Result<f64, &'static str> {
            if channel >= CHANNELS {
                return Err("Canale sensoriale non valido");
            }

            let raw = sensors
                .get(channel)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(0.);
            let input = if channel < 11 { raw * 2. - 1. } else { raw };
            Ok(input * weights[channel] + weights[CHANNELS + channel])
        };
        let mut values = Vec::with_capacity(visual.len());
        for i in 0..visual.len() {
            let value = if mapping == 1 {
                term(i % CHANNELS)?
            } else {
                let mut value = term(usize::from(visual[i]))?;
                if physics[i] >= 11 {
                    value += physics_gain * term(physics[i] as usize)?;
                }
                if road[i] >= 18 {
                    value += physics_gain * term(road[i] as usize)?;
                }
                value
            };
            values.push(0.7 * value);
        }
        Ok(values)
    }
}
pub fn update(
    mean: &[f64],
    sigma: &[f64],
    scales: &[f64],
    trials: &[f64],
    groups: &[u32],
) -> Result<Vec<f64>, &'static str> {
    let width = mean.len();
    let count = groups.len();
    if width == 0
        || count < 2
        || sigma.len() != width
        || scales.len() != width
        || trials.len() != count * width
    {
        return Err("Dimensioni dell'ottimizzatore non valide");
    }
    if groups.iter().all(|g| *g == groups[0]) {
        return Ok([mean, sigma].concat());
    }
    let elite_count = (count / 2).min(count.div_ceil(4).max(2)).max(1);
    let elite_weights: Vec<_> = (1..=elite_count)
        .map(|rank| (elite_count as f64 + 0.5).ln() - (rank as f64).ln())
        .collect();
    let weight_total = elite_weights.iter().sum::<f64>();
    let mut weights = vec![0.; count];
    let mut scale_weights = vec![0.; count];
    for (i, weight) in elite_weights.into_iter().enumerate() {
        let weight = weight / weight_total;
        weights[i] = weight;
        weights[count - 1 - i] = -weight;
        scale_weights[i] = weight;
    }
    let mut start = 0;
    while start < count {
        let mut end = start + 1;
        while end < count && groups[end] == groups[start] {
            end += 1;
        }
        let samples = (end - start) as f64;
        let tied = weights[start..end].iter().sum::<f64>() / samples;
        let tied_scale = scale_weights[start..end].iter().sum::<f64>() / samples;
        weights[start..end].fill(tied);
        scale_weights[start..end].fill(tied_scale);
        start = end;
    }
    let scale_total = scale_weights.iter().sum::<f64>().max(1e-12);
    let trials = trials.chunks_exact(width);
    let mut result = vec![0.; 2 * width];
    for j in 0..width {
        let (direction, variance) = trials.clone().zip(&weights).zip(&scale_weights).fold(
            (0., 0.),
            |(direction, variance), ((trial, weight), scale)| {
                let delta = trial[j] - mean[j];
                (
                    direction + weight * delta,
                    variance + scale * (delta * delta),
                )
            },
        );
        result[j] = (mean[j] + 0.325 * direction).clamp(-8., 8.);
        result[width + j] = (0.85 * (sigma[j] * sigma[j]) + 0.15 * variance / scale_total)
            .sqrt()
            .clamp(scales[j] * 0.5, scales[j] * 3.);
    }
    Ok(result)
}
pub fn sample(
    mean: &[f64],
    sigma: &[f64],
    variation: &[f64],
    scale: f64,
    mirrored: bool,
) -> Result<Vec<f64>, &'static str> {
    if mean.len() != sigma.len() || mean.len() != variation.len() {
        return Err("Dimensioni del campione non valide");
    }
    let values = mean
        .iter()
        .zip(sigma)
        .zip(variation)
        .map(|((&value, &sigma), &draw)| {
            if mirrored {
                (2. * value - draw).clamp(-8., 8.)
            } else {
                let radius = (8. - value.abs()).max(0.);
                value + (draw * sigma * scale).clamp(-radius, radius)
            }
        })
        .collect::<Vec<_>>();
    Ok(values)
}
pub fn explore(sigma: &[f64], scales: &[f64], stagnation: u32) -> Result<Vec<f64>, &'static str> {
    if sigma.len() != scales.len() {
        return Err("Dimensioni dell'esplorazione non valide");
    }
    if stagnation < 3 {
        return Ok(sigma.to_vec());
    }
    let values = sigma
        .iter()
        .zip(scales)
        .map(|(current, initial)| (current * 1.2).max(initial * 0.8).min(initial * 3.))
        .collect::<Vec<_>>();
    Ok(values)
}
pub fn scale_mutation(values: &[f64], child: &[f64], factor: f64) -> Vec<f64> {
    let mut shrink = 1_f64;
    let delta: Vec<_> = values
        .iter()
        .zip(child)
        .map(|(&v, &c)| {
            let d = (c - v) * factor;
            if d != 0. {
                shrink = shrink.min((8. - v.abs()) / d.abs());
            }
            d
        })
        .collect();
    values
        .iter()
        .zip(delta)
        .map(|(v, d)| v + d * shrink * (1. - 1e-12))
        .collect()
}
pub fn mirror(values: &[f64], child: &[f64]) -> Vec<f64> {
    values
        .iter()
        .zip(child)
        .map(|(v, c)| (2. * v - c).clamp(-8., 8.))
        .collect()
}
pub fn normal(a: f64, b: f64) -> f64 {
    (-2. * a.max(1e-9).ln()).sqrt() * (std::f64::consts::TAU * b).cos()
}
pub fn radius(amount: f64, stagnation: u32) -> f64 {
    amount.max(0.) / 0.16 * (1. + f64::from(stagnation) * 0.055).min(2.2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_neurons_and_exclusive_pedals() {
        let weights = [0., -2., 1., 0.];
        assert_eq!(readout(vec![0.], &weights, 1, 1, 0, 1.).unwrap().0, [0.; 3]);
        for v in [-1., 1.] {
            let [_, gas, brake] = readout(vec![v], &weights, 1, 1, 0, 0.).unwrap().0;
            assert_eq!(gas * brake, 0.);
            assert_eq!(gas > 0., v < 0.);
            assert_eq!(brake > 0., v > 0.);
        }
    }
    #[test]
    fn ties_do_not_select_by_index() {
        assert_eq!(
            update(&[0.], &[1.], &[1.], &[2., 3.], &[0, 0]).unwrap(),
            [0., 1.]
        );
        let run = |trials: &[f64]| update(&[0.], &[1.], &[1.], trials, &[0, 0, 2, 3]).unwrap();
        let a = run(&[2., 3., 1., 0.]);
        assert_eq!(a, run(&[3., 2., 1., 0.]));
        assert!(a[0] > 0.);
    }
    #[test]
    fn opposite_children_and_stagnation() {
        let mean = [7.75, -7.75];
        let child = sample(&mean, &[1., 1.], &[2., -2.], 1., false).unwrap();
        assert_eq!(child, [8., -8.]);
        assert_eq!(mirror(&mean, &child), [7.5, -7.5]);
        assert_eq!(radius(0.16, 100), 2.2);
        assert_eq!(explore(&[0.5], &[1.], 2).unwrap(), [0.5]);
        assert_eq!(explore(&[0.5], &[1.], 3).unwrap(), [0.8]);
    }

    #[test]
    fn rejects_short_policies_and_zeros_nan_activity() {
        let map = Mapping {
            visual: &[0],
            physics: &[],
            road: &[],
        };
        assert!(map.inputs(&[], &[], 1, 1.).is_err());
        assert!(readout(vec![1.], &[], 1, 1, 0, 0.).is_err());
        let (commands, features) = readout(vec![f64::NAN], &[1.; 4], 1, 1, 0, 1.).unwrap();
        assert_eq!(commands, [0.; 3]);
        assert_eq!(features, [0.]);
        let weights = [0.1, 0.2, 0.3, 0.4, 0., 0.];
        let mixed = readout(vec![f64::NAN, 0.25], &weights, 2, 2, 0, 0.).unwrap();
        assert_eq!(
            mixed,
            readout(vec![0., 0.25], &weights, 2, 2, 0, 0.).unwrap()
        );
        assert!(mixed.0[1] > 0.);
    }
}
