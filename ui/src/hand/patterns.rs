//! أشكال فحص الشاشة اللي بدها دقة بكسل: كل بكسل محسوب لحاله، وبحجم الشاشة الحقيقي، فتكبير ويندوز ما بيغيّرها.
use leptos::html::Canvas;
use leptos::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, ImageData};

type Rgb = [u8; 3];
/// ‏(x, y, العرض, الارتفاع) ← اللون
type Draw = fn(i32, i32, i32, i32) -> Rgb;

const BLACK: Rgb = [0; 3];
const WHITE: Rgb = [255; 3];

pub fn of(name: &str) -> Option<Draw> {
    Some(match name {
        "master" => master,
        "lines" => lines,
        "gamma" => gamma,
        "bright" => bright,
        "dark" => dark,
        "steps" => steps,
        _ => return None,
    })
}

const fn gray(v: u8) -> Rgb {
    [v; 3]
}

/// إطار على آخر بكسل، شبكة، دوائر، ألوان، ودرجات: نظرة وحدة على كل إشي
fn master(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    let cell = h / 12;
    let (dx, dy) = (x - w / 2, y - h / 2);
    let ring = |cx: i32, cy: i32, r: i32| (((x - cx) as f64).hypot((y - cy) as f64) - r as f64).abs() < 1.5;
    let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
    let corner = |a: i32, full: i32| if a < full / 2 { cell * 2 } else { full - cell * 2 };
    if edge || ring(corner(x, w), corner(y, h), cell * 3 / 2) || ring(w / 2, h / 2, cell * 5) {
        return WHITE;
    }
    if dx.abs() < cell * 4 {
        let at = |n: i32| (dx + cell * 4) * n / (cell * 8);
        if (-cell * 2..0).contains(&dy) {
            let bit = |n: i32| if (7 - at(8)) & n != 0 { 255 } else { 0 };
            return [bit(2), bit(4), bit(1)];
        }
        if (0..cell * 2).contains(&dy) {
            return gray((at(16) * 17) as u8);
        }
    }
    if dx % cell == 0 || dy % cell == 0 { WHITE } else { gray(64) }
}

/// ستة أقسام: خطوط ومربعات من بكسل واحد ومن بكسلين
fn lines(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    let size = if y < h / 2 { 1 } else { 2 };
    let (a, b) = (x / size % 2, y / size % 2);
    let on = match x * 3 / w {
        0 => a,
        1 => b,
        _ => a ^ b,
    };
    if on == 1 { WHITE } else { BLACK }
}

pub const GAMMAS: [f64; 5] = [1.8, 2.0, 2.2, 2.4, 2.6];

/// خطوط أسود وأبيض من بعيد بتبيّن رمادي بنص الضو. المربع اللي بيختفي جوّاها هو gamma الشاشة
fn gamma(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    let column = x * 5 / w;
    let (left, wide) = (w * column / 5, w / 5);
    if (x - left - wide / 2).abs() < wide / 4 && (y - h / 2).abs() < h / 5 {
        return gray((255.0 * 0.5f64.powf(1.0 / GAMMAS[column as usize])).round() as u8);
    }
    if y % 2 == 0 { BLACK } else { WHITE }
}

/// عشرين مربع بصفين، كل واحد أقرب للخلفية من اللي قبله
fn boxes(x: i32, y: i32, w: i32, h: i32) -> Option<i32> {
    let (column, row) = (x * 10 / w, y * 2 / h);
    let (dx, dy) = ((x - w * (2 * column + 1) / 20).abs(), (y - h * (2 * row + 1) / 4).abs());
    (dx < w / 30 && dy < h / 8).then_some(row * 10 + column)
}

fn bright(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    boxes(x, y, w, h).map_or(WHITE, |n| gray((235 + n) as u8))
}

fn dark(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    boxes(x, y, w, h).map_or(BLACK, |n| gray((20 - n) as u8))
}

/// ‏32 درجة لكل لون: كل درجة لازم تفرق عن اللي جنبها
fn steps(x: i32, y: i32, w: i32, h: i32) -> Rgb {
    let v = (x * 32 / w * 255 / 31) as u8;
    match y * 4 / h {
        0 => gray(v),
        1 => [v, 0, 0],
        2 => [0, v, 0],
        _ => [0, 0, v],
    }
}

/// `size` حجم الشاشة بالبكسل عند ويندوز
#[component]
pub fn Exact(draw: Draw, size: (u32, u32)) -> impl IntoView {
    let canvas = NodeRef::<Canvas>::new();
    Effect::new(move |_| {
        let Some(c) = canvas.get() else { return };
        let (w, h) = size;
        c.set_width(w);
        c.set_height(h);
        let mut all = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let [r, g, b] = draw(x, y, w as i32, h as i32);
                all.extend([r, g, b, 255]);
            }
        }
        let paint = || {
            let context = c.get_context("2d").ok()??.dyn_into::<CanvasRenderingContext2d>().ok()?;
            let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&all), w, h).ok()?;
            context.put_image_data(&image, 0.0, 0.0).ok()
        };
        let _ = paint();
    });
    view! { <canvas node_ref=canvas aria-hidden="true"></canvas> }
}
