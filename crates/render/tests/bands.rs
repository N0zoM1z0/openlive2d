//! Pictures are drawn in bands of rows by several threads. Nobody may see it.

use l2d_render::{Image, Texture, place, set_threads};

/// Colors and holes everywhere, different in every pixel.
fn picture(width: usize, height: usize) -> Image {
    let mut image = Image::new(width, height);
    for (i, p) in image.data.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        if (x / 9 + y / 7) % 3 != 0 {
            let alpha = 255 - (x * y % 100) as u8;
            *p = [alpha / 2, (x % 90) as u8, (y % 80) as u8, alpha];
        }
    }
    image
}

#[test]
fn threads_and_bands_leave_no_trace() {
    let picture = Texture::new(picture(130, 90));
    let (sin, cos) = 0.4f32.sin_cos();
    let matrix = [cos * 1.3, sin * 1.3, -sin * 1.3, cos * 1.3, 50.0, 8.0];
    for samples in [1, 2, 4] {
        set_threads(1);
        let alone = place(&picture, &matrix, [220, 201], samples).unwrap();
        assert!(alone.data.iter().filter(|p| p[3] > 0).count() > 8000);
        for threads in [2, 5, 50] {
            set_threads(threads);
            let together = place(&picture, &matrix, [220, 201], samples).unwrap();
            assert!(
                alone.data == together.data,
                "{samples} samples, {threads} threads"
            );
        }
        // The upper part alone ends in the middle of a band.
        let upper = place(&picture, &matrix, [220, 75], samples).unwrap();
        assert!(alone.data[..220 * 75] == upper.data, "{samples} samples");
    }
}
