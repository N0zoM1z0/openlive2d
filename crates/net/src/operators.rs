//! What the steps of a network do.

use crate::{Error, Operator, Tensor, fail};

/// `c = a * b + c` for matrices without gaps: `a` has m rows and k columns, `b`
/// k rows and n columns.
fn multiply([m, k, n]: [usize; 3], a: &[f32], b: &[f32], c: &mut [f32]) {
    assert!(a.len() == m * k && b.len() == k * n && c.len() == m * n);
    let step = |n: usize| n as isize;
    // SAFETY: the sizes were just checked, and rows stand one after the other.
    unsafe {
        matrixmultiply::sgemm(
            m,
            k,
            n,
            1.0,
            a.as_ptr(),
            step(k),
            1,
            b.as_ptr(),
            step(n),
            1,
            1.0,
            c.as_mut_ptr(),
            step(n),
            1,
        );
    }
}

/// Batches, channels, height and width.
fn picture(t: &Tensor) -> Result<[usize; 4], Error> {
    let shape = <[usize; 4]>::try_from(t.shape.as_slice());
    shape.map_err(|_| Error(format!("{:?} is not a picture", t.shape)))
}

/// How often a window fits, with the borders.
fn places(size: usize, window: usize, step: usize, borders: usize) -> Result<usize, Error> {
    match (size + borders).checked_sub(window) {
        Some(rest) if window > 0 => Ok(rest / step + 1),
        _ => fail("a window is larger than the picture"),
    }
}

fn convolve(inputs: &[&Tensor], strides: [usize; 2], pads: [usize; 4]) -> Result<Tensor, Error> {
    let (x, weights) = (inputs[0], inputs[1]);
    let [batches, channels, height, width] = picture(x)?;
    let [out, deep, kh, kw] = picture(weights)?;
    let bias = inputs.get(2).filter(|b| !b.data.is_empty());
    if deep != channels || bias.is_some_and(|b| b.data.len() != out) {
        return fail("a convolution does not fit its input");
    }
    let oh = places(height, kh, strides[0], pads[0] + pads[2])?;
    let ow = places(width, kw, strides[1], pads[1] + pads[3])?;
    let area = oh * ow;
    let mut data = vec![0.0; batches * out * area];
    let lines = channels * kh * kw;
    let simple = [kh, kw] == [1, 1] && strides == [1, 1] && pads == [0; 4];
    // What each weight meets at all places of the window.
    let mut met = vec![0.0; if simple { 0 } else { lines * area }];
    for b in 0..batches {
        let x = &x.data[b * channels * height * width..][..channels * height * width];
        if !simple {
            for (line, to) in met.chunks_exact_mut(area).enumerate() {
                let (c, ky, kx) = (line / (kh * kw), line / kw % kh, line % kw);
                let x = &x[c * height * width..][..height * width];
                for (oy, row) in to.chunks_exact_mut(ow).enumerate() {
                    let y = (oy * strides[0] + ky).wrapping_sub(pads[0]);
                    if y >= height {
                        row.fill(0.0);
                        continue;
                    }
                    let x = &x[y * width..][..width];
                    for (ox, v) in row.iter_mut().enumerate() {
                        let at = (ox * strides[1] + kx).wrapping_sub(pads[1]);
                        *v = x.get(at).copied().unwrap_or(0.0);
                    }
                }
            }
        }
        let to = &mut data[b * out * area..][..out * area];
        if let Some(bias) = bias {
            let rows = to.chunks_exact_mut(area).zip(&bias.data);
            rows.for_each(|(row, b)| row.fill(*b));
        }
        let from = if simple { x } else { &met };
        multiply([out, lines, area], &weights.data, from, to);
    }
    Tensor::new(&[batches, out, oh, ow], data)
}

fn largest(
    x: &Tensor,
    kernel: [usize; 2],
    strides: [usize; 2],
    pads: [usize; 4],
) -> Result<Tensor, Error> {
    let [batches, channels, height, width] = picture(x)?;
    let oh = places(height, kernel[0], strides[0], pads[0] + pads[2])?;
    let ow = places(width, kernel[1], strides[1], pads[1] + pads[3])?;
    let mut data = Vec::with_capacity(batches * channels * oh * ow);
    for x in x.data.chunks_exact(height * width) {
        for oy in 0..oh {
            for ox in 0..ow {
                let mut most = f32::NEG_INFINITY;
                for ky in 0..kernel[0] {
                    let y = (oy * strides[0] + ky).wrapping_sub(pads[0]);
                    for kx in 0..kernel[1] {
                        let at = (ox * strides[1] + kx).wrapping_sub(pads[1]);
                        if y < height && at < width {
                            most = most.max(x[y * width + at]);
                        }
                    }
                }
                data.push(most);
            }
        }
    }
    Tensor::new(&[batches, channels, oh, ow], data)
}

fn layer(inputs: &[&Tensor], transposed: bool) -> Result<Tensor, Error> {
    let (x, weights) = (inputs[0], inputs[1]);
    let bias = inputs.get(2);
    let (&[rows, n], &[a, b]) = (x.shape.as_slice(), weights.shape.as_slice()) else {
        return fail("a layer needs matrices");
    };
    let (out, deep) = if transposed { (a, b) } else { (b, a) };
    if deep != n || bias.is_some_and(|b| b.data.len() != out) {
        return fail("a layer does not fit its input");
    }
    let mut data = Vec::with_capacity(rows * out);
    for x in x.data.chunks_exact(n) {
        for o in 0..out {
            let start = bias.map_or(0.0, |b| b.data[o]);
            let sum: f32 = match transposed {
                true => x
                    .iter()
                    .zip(&weights.data[o * n..])
                    .map(|(x, w)| x * w)
                    .sum(),
                false => (0..n).map(|i| x[i] * weights.data[i * out + o]).sum(),
            };
            data.push(sum + start);
        }
    }
    Tensor::new(&[rows, out], data)
}

impl Operator {
    pub fn run(&self, inputs: &[&Tensor]) -> Result<Tensor, Error> {
        let needed = match self {
            Operator::Conv { .. } | Operator::Add | Operator::Layer { .. } => 2,
            _ => 1,
        };
        if inputs.len() < needed {
            return fail("a step has too few inputs");
        }
        let x = inputs[0];
        match self {
            Operator::Conv { strides, pads } => convolve(inputs, *strides, *pads),
            Operator::MaxPool {
                kernel,
                strides,
                pads,
            } => largest(x, *kernel, *strides, *pads),
            Operator::Relu => {
                let data = x.data.iter().map(|v| v.max(0.0)).collect();
                Tensor::new(&x.shape, data)
            }
            Operator::Add => {
                let y = inputs[1];
                if x.shape != y.shape {
                    return fail("only equal shapes can be added");
                }
                let data = x.data.iter().zip(&y.data).map(|(a, b)| a + b).collect();
                Tensor::new(&x.shape, data)
            }
            Operator::Average => {
                let [batches, channels, height, width] = picture(x)?;
                let area = height * width;
                let mean = |c: &[f32]| c.iter().sum::<f32>() / area as f32;
                let data = x.data.chunks_exact(area.max(1)).map(mean).collect();
                Tensor::new(&[batches, channels, 1, 1], data)
            }
            Operator::Flatten => {
                let first = x.shape.first().copied().unwrap_or(1);
                let rest = x.shape.iter().skip(1).product();
                Tensor::new(&[first, rest], x.data.clone())
            }
            Operator::Layer { transposed } => layer(inputs, *transposed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tensor(shape: &[usize], data: &[f32]) -> Tensor {
        Tensor::new(shape, data.to_vec()).unwrap()
    }

    #[test]
    fn windows_move_over_pictures_with_borders() {
        let x = tensor(&[1, 1, 3, 3], &[1., 2., 3., 4., 5., 6., 7., 8., 9.]);
        let sum = tensor(&[1, 1, 2, 2], &[1.0; 4]);
        let out = convolve(&[&x, &sum], [1, 1], [0; 4]).unwrap();
        assert_eq!(out, tensor(&[1, 1, 2, 2], &[12., 16., 24., 28.]));
        // Two steps at a time, with a border at the top and on the left.
        let bias = tensor(&[1], &[0.5]);
        let out = convolve(&[&x, &sum, &bias], [2, 2], [1, 1, 0, 0]).unwrap();
        assert_eq!(out, tensor(&[1, 1, 2, 2], &[1.5, 5.5, 11.5, 28.5]));
        let out = largest(&x, [2, 2], [2, 2], [1, 1, 0, 0]).unwrap();
        assert_eq!(out, tensor(&[1, 1, 2, 2], &[1., 3., 7., 9.]));
        assert!(convolve(&[&x, &tensor(&[1, 2, 1, 1], &[1.0; 2])], [1, 1], [0; 4]).is_err());
        assert!(largest(&x, [5, 5], [1, 1], [0; 4]).is_err());
    }

    #[test]
    fn layers_take_matrices_either_way() {
        let x = tensor(&[1, 2], &[1., 10.]);
        let rows = tensor(&[3, 2], &[1., 2., 3., 4., 5., 6.]);
        let columns = tensor(&[2, 3], &[1., 3., 5., 2., 4., 6.]);
        let want = tensor(&[1, 3], &[21., 43., 65.]);
        assert_eq!(layer(&[&x, &rows], true).unwrap(), want);
        assert_eq!(layer(&[&x, &columns], false).unwrap(), want);
        assert!(layer(&[&x, &rows], false).is_err());
    }
}
