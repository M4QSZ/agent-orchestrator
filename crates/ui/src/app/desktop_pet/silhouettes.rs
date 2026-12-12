use super::{Path, PathBuilder};

pub(super) fn outline(shape: usize) -> Path {
    let mut p = PathBuilder::new();
    match shape {
        0 => {
            // Bellflower with a folded calyx and three hanging petals.
            p.move_to(40., 25.);
            p.cubic_to(39., 9., 57., 7., 64., 23.);
            p.cubic_to(83., 0., 99., 13., 86., 28.);
            p.cubic_to(118., 40., 102., 68., 118., 85.);
            p.cubic_to(126., 105., 98., 113., 84., 101.);
            p.cubic_to(78., 122., 50., 122., 44., 101.);
            p.cubic_to(29., 113., 2., 104., 11., 85.);
            p.cubic_to(29., 64., 10., 43., 40., 25.);
        }
        1 => {
            // An orbital capsule with short swept fins, wider on the trailing edge.
            p.move_to(22., 60.);
            p.cubic_to(25., -3., 106., 3., 107., 52.);
            p.quad_to(129., 45., 117., 69.);
            p.quad_to(115., 79., 104., 82.);
            p.cubic_to(86., 128., 34., 114., 23., 85.);
            p.cubic_to(-3., 92., 6., 66., 22., 60.);
        }
        2 => {
            // Two unequal peaks above a shared snow line.
            p.move_to(11., 90.);
            p.line_to(39., 29.);
            p.quad_to(50., 2., 62., 25.);
            p.line_to(70., 40.);
            p.quad_to(82., 15., 93., 38.);
            p.line_to(117., 89.);
            p.cubic_to(128., 119., 1., 121., 11., 90.);
        }
        3 => {
            // A tumbled stone with a high shoulder and a broad, flat base.
            p.move_to(10., 76.);
            p.cubic_to(11., 44., 35., 18., 77., 18.);
            p.cubic_to(105., 18., 114., 40., 118., 75.);
            p.cubic_to(121., 102., 99., 110., 62., 110.);
            p.cubic_to(31., 110., 9., 105., 10., 76.);
        }
        4 => {
            // Separate ear roots and a full cheek on each side of the jaw.
            p.move_to(33., 53.);
            p.cubic_to(9., 2., 48., -12., 58., 43.);
            p.quad_to(64., 42., 70., 43.);
            p.cubic_to(77., -9., 117., 0., 95., 53.);
            p.cubic_to(132., 87., 109., 117., 64., 117.);
            p.cubic_to(19., 117., -4., 87., 33., 53.);
        }
        5 => {
            // Twin curled wing tips and a small heart-shaped tail.
            p.move_to(64., 33.);
            p.cubic_to(40., 9., 6., 14., 10., 40.);
            p.quad_to(15., 49., 22., 49.);
            p.cubic_to(3., 66., 17., 88., 42., 90.);
            p.cubic_to(54., 92., 51., 108., 64., 115.);
            p.cubic_to(77., 108., 74., 92., 86., 90.);
            p.cubic_to(111., 88., 125., 66., 106., 49.);
            p.quad_to(116., 45., 118., 37.);
            p.cubic_to(119., 10., 88., 9., 64., 33.);
        }
        6 => {
            // Gliding diamond ray with a curled pennant tail.
            p.move_to(12., 55.);
            p.cubic_to(39., 39., 45., 13., 64., 13.);
            p.cubic_to(83., 13., 91., 42., 116., 55.);
            p.cubic_to(135., 70., 96., 74., 83., 91.);
            p.quad_to(77., 101., 70., 101.);
            p.quad_to(79., 113., 94., 104.);
            p.cubic_to(89., 123., 65., 117., 61., 102.);
            p.cubic_to(41., 100., 43., 86., 24., 79.);
            p.quad_to(-3., 70., 12., 55.);
        }
        7 => {
            p.move_to(21., 50.);
            p.cubic_to(-3., 24., 34., -4., 51., 26.);
            p.quad_to(64., 23., 77., 26.);
            p.cubic_to(94., -4., 131., 24., 107., 50.);
            p.cubic_to(133., 97., 100., 114., 64., 114.);
            p.cubic_to(28., 114., -5., 97., 21., 50.);
        }
        8 => {
            // A curved mainsail above a hull with two upturned ends.
            p.move_to(20., 69.);
            p.cubic_to(47., 52., 55., 27., 53., 17.);
            p.quad_to(52., 6., 64., 12.);
            p.cubic_to(88., 23., 105., 50., 105., 69.);
            p.quad_to(124., 60., 118., 82.);
            p.cubic_to(105., 126., 23., 126., 10., 82.);
            p.quad_to(4., 62., 20., 69.);
        }
        9 => {
            // Two unequal leaves join the bulb through a short, solid stem.
            p.move_to(59., 49.);
            p.line_to(58., 41.);
            p.cubic_to(37., 43., 24., 32., 23., 17.);
            p.cubic_to(38., 13., 54., 18., 62., 33.);
            p.cubic_to(69., 14., 85., 8., 105., 10.);
            p.cubic_to(105., 29., 89., 40., 69., 41.);
            p.line_to(68., 49.);
            p.cubic_to(134., 49., 131., 118., 64., 118.);
            p.cubic_to(-3., 118., -6., 49., 59., 49.);
        }
        10 => {
            p.move_to(13., 73.);
            p.cubic_to(13., 37., 33., 13., 64., 13.);
            p.cubic_to(95., 13., 115., 37., 115., 73.);
            p.cubic_to(115., 91., 126., 98., 114., 106.);
            p.cubic_to(99., 116., 89., 88., 82., 102.);
            p.cubic_to(75., 122., 53., 122., 46., 102.);
            p.cubic_to(39., 88., 29., 116., 14., 106.);
            p.cubic_to(2., 98., 13., 91., 13., 73.);
        }
        11 => {
            // Sweep the tail away from the round, low-set head.
            p.move_to(10., 75.);
            p.cubic_to(10., 48., 29., 37., 55., 33.);
            p.cubic_to(86., 29., 94., 10., 105., 10.);
            p.cubic_to(116., 10., 108., 33., 101., 42.);
            p.cubic_to(130., 29., 119., 56., 106., 68.);
            p.cubic_to(101., 73., 104., 117., 55., 117.);
            p.cubic_to(28., 117., 10., 98., 10., 75.);
        }
        // Pointed ears for the small cat, fox and dog icons.
        _ => {
            p.move_to(16., 53.);
            p.quad_to(10., -5., 47., 29.);
            p.quad_to(64., 24., 81., 29.);
            p.quad_to(118., -5., 112., 53.);
            p.cubic_to(130., 134., -2., 134., 16., 53.);
        }
    }
    p.close();
    p.finish().unwrap()
}
