fn srgb_to_linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(channel: f64) -> f64 {
    let encoded = if channel <= 0.0031308 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    };
    encoded.clamp(0.0, 1.0)
}

pub fn srgb_to_oklab([red, green, blue]: [f64; 3]) -> [f64; 3] {
    let [red, green, blue] = [red, green, blue].map(srgb_to_linear);
    let long = (0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue).cbrt();
    let medium = (0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue).cbrt();
    let short = (0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue).cbrt();
    [
        0.2104542553 * long + 0.7936177850 * medium - 0.0040720468 * short,
        1.9779984951 * long - 2.4285922050 * medium + 0.4505937099 * short,
        0.0259040371 * long + 0.7827717662 * medium - 0.8086757660 * short,
    ]
}

pub fn oklab_to_srgb([lightness, a, b]: [f64; 3]) -> [f64; 3] {
    let long = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let medium = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let short = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        linear_to_srgb(4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short),
        linear_to_srgb(-1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short),
        linear_to_srgb(-0.0041960863 * long - 0.7034186147 * medium + 1.7076147010 * short),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_round_trip() {
        for colour in [[1.0, 0.0, 0.0], [0.2, 0.4, 0.8], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]] {
            let back = oklab_to_srgb(srgb_to_oklab(colour));
            for (got, want) in back.iter().zip(colour) {
                assert!((got - want).abs() < 1e-4, "{colour:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn white_is_lightness_one_without_hue() {
        let [l, a, b] = srgb_to_oklab([1.0, 1.0, 1.0]);
        assert!((l - 1.0).abs() < 1e-4 && a.abs() < 1e-4 && b.abs() < 1e-4);
    }
}
