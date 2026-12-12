//! The acceptance tests of the hybrid layout: a collage, a book spread, and
//! a document changed by what a review of its proof says, and brought back.
//! Each is made as a PNG proof and as a PDF by the same painter.
//!
//! With `UZOR_HYBRID_SAMPLES` set to a directory, the proofs and the PDFs are
//! written there too, to be looked at and set beside each other by another
//! tool.
//!
//! The pictures here are few and made by the test, not photographs. What they
//! show is what the layout does with them — that an original stays as it
//! came, that an outline follows a mask, that text goes round a silhouette,
//! that a change is taken back — and not what a collage of photographs looks
//! like.

use std::path::{Path, PathBuf};

use super::asset::{Bitmap, Bitmaps};
use super::model::{
    Adjustment, Align, AssetKind, Content, Fit, Frame, GradientMask, GroupContent, Hyphen, Mask, Master, Method, Object, Outline, Page, Picture, Project, Shadow,
    ShapeContent, Style, TextContent, TextStyle, Texture, TextureSource, mm, spine_of,
};
use super::paint::{PaintOptions, PaintReport};
use super::patch::History;
use super::project::{ASSET_DIR, scratch};
use super::{analyse, patch, preflight, presets, project, render, review, sha256, sheets};

/// A proof is looked at, not printed from: what has to be pixels is taken at
/// a screen's resolution, and never with the guides on.
const PROOF: PaintOptions = PaintOptions { show_reference: false, raster_ppi: 150.0, guides: false };

/// What the book spread sets: sixteen paragraphs, more than one page holds.
const PROSE: &str = "\
{body}Бумага, на которой печатается книга, начинается с дерева и с воды, но для наборщика она начинается с листа \
заданного формата: с его долей, с полей и с того места, где пройдёт сгиб. От этих немногих линий зависит всё \
остальное — и размер шрифта, и длина строки, и то, насколько легко будет читать страницу.

{body}Разворот читается иначе, чем отдельная страница: глаз перебегает с левой страницы на правую, и строка, которая \
кончается у самого сгиба, должна кончаться так, чтобы читателю хотелось её продолжить. Поэтому текст проводят из \
рамки в рамку через сгиб, а картинки, которые должны стоять поперёк, ставят на развороте, а не на странице.

{body}Картинка поперёк сгиба требует осторожности: то, что важно, не должно попадать в самую середину, где корешок \
стягивает листы. Полосу для корешка оставляют пустой, а если без текста на ней не обойтись, наборщик ставит там \
только мелкий текст, который не жалко.

{body}Вёрстка начинается с того, что на страницу накладывают сетку: колонки и строки, которые читатель никогда не \
увидит, но по которым встанет всё. Сетка не догма: картинку можно пустить через несколько колонок, заголовок — \
снять с сетки совсем, но каждый раз, когда что-то с неё сходит, это должно быть решением, а не случайностью.

{body}Когда полосы собраны, их проверяют: не вылез ли текст за обрезное поле, не осталось ли на странице висячих \
строк, не слишком ли мелки картинки для того размера, в котором они стоят. Ошибки, найденные на экране, стоят \
минут; те же ошибки, найденные после печати, стоят тираж.

{body}Шрифт для книги выбирают не по красоте отдельной буквы, а по тому, как он ведёт себя в длинной строке: по \
ровному цвету набора, по открытым счётчикам, по тому, сколько воздуха остаётся внутри букв. Антиква с засечками \
ведёт глаз по строке; гротеск просит либо более короткой строки, либо более крупного кегля.

{body}Иллюстрации ставят так, чтобы они не разрывали фразу: лучше всего после конца абзаца или поперёк разворота, \
где текст уже перешёл из рамки в рамку. Картинку, повёрнутую на несколько градусов, читатель принимает как живую; \
картинку, обрезанную полями без смысла, — как ошибку.

{body}Тень на макете падает в одну сторону. Если одна карточка отбрасывает тень вниз, а соседняя вправо, глаз \
замечает это раньше, чем успевает понять причину. Поэтому у документа бывает один свет, и каждый предмет на \
странице бросает тень по нему.

{body}Цвет в книге — расход. Даже там, где печать цветная, цвет заставляют работать на смысл: выделить заголовок, \
отделить врезку от основного текста, показать, что две картинки принадлежат одной главе. Цвет, который ничего \
не значит, утомляет раньше, чем его замечают.

{body}Перед тем как отдать документ, его читают с распечатки. На экране всё выглядит собраннее, чем есть: и слишком \
длинная строка, и тень, заехавшая на текст, и картинка, которая на бумаге выйдет темнее, чем была на экране. \
Полчаса с бумагой экономят тираж.

{body}Печатник получает не макет, а файл: что в нём вложено, то и получится. Поэтому в файл уходят только те \
картинки, те шрифты и те цвета, которые документ называет сам, а всё остальное — черновики, запасные варианты, \
сами оригиналы — остаётся на машине наборщика.

{body}Длина строки — не вкус, а мера: больше семидесяти знаков в строке глаз начинает сбиваться и терять начало \
следующей, меньше сорока — спотыкаться о каждое слово. Оттого на широкой полосе текст делят на две колонки, а не \
растягивают от края до края.

{body}Поля держат страницу: широкие снаружи, где рука лежит на книге, уже у корешка, где бумага уходит в шитьё. \
Белое поле — не пустое место, а часть набора: оно даёт глазу отдых и показывает, где начинается текст.

{body}Подпись под картинкой стоит ближе к картинке, чем к тексту над ней: что рядом, то вместе, и читатель судит \
о принадлежности по расстоянию. И подпись не пересказывает того, что видно на картинке, а говорит о том, чего на \
ней нет.

{body}Номера страниц ставят так, чтобы они не спорили с текстом: внизу, у самого края поля или у корешка, шрифтом \
на пару пунктов мельче основного. Читатель должен найти номер, а не наткнуться на него раньше, чем искал.

{body}И только после этого документ отдают. Хорошая вёрстка не заметна: читатель открывает книгу и читает, не думая \
о том, где стояли рамки и почему строка оборвалась именно здесь. Всё, что наборщик рассчитывал, сработало.";

/// An image brought into the project as an original, from a file of its own:
/// what a project starts from. The file is left where it was written.
fn imported(dir: &Path, project: &mut Project, bitmaps: &mut Bitmaps, id: &str, bitmap: Bitmap) -> PathBuf {
    let file = dir.join(format!("{id}-in.png"));
    std::fs::write(&file, bitmap.encode_png().unwrap()).unwrap();
    project::import_original(dir, project, bitmaps, id, &file).unwrap();
    file
}

/// An image from what each of its pixels is: (`x`, `y`) in pixels, and what
/// is drawn there.
fn picture(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Bitmap {
    let mut bitmap = Bitmap::new(width, height);
    for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
        px.copy_from_slice(&pixel(at as u32 % width, at as u32 / width));
    }
    bitmap
}

/// A red-orange ball on nothing: transparent around it, with a soft edge.
fn ball() -> Bitmap {
    picture(64, 64, |x, y| {
        let (across, down) = (f64::from(x) + 0.5 - 32.0, f64::from(y) + 0.5 - 32.0);
        let alpha = (30.5 - across.hypot(down)).clamp(0.0, 1.0);
        [220, (70.0 + 60.0 * across / 30.0) as u8, 40, (alpha * 255.0) as u8]
    })
}

/// A field of colour that changes across it: green one way, blue the other.
fn scene() -> Bitmap {
    picture(48, 32, |x, y| [(30 + x * 2) as u8, (150 - y * 2) as u8, (60 + x * 4) as u8, 255])
}

/// A cream band over a blue field.
fn stripes() -> Bitmap {
    picture(160, 160, |_, y| if y < 40 { [245, 235, 215, 255] } else { [40, 60, 160, 255] })
}

/// A disc with a soft edge: a mask.
fn disc() -> Bitmap {
    picture(64, 64, |x, y| {
        let (across, down) = (f64::from(x) + 0.5 - 32.0, f64::from(y) + 0.5 - 32.0);
        [255, 255, 255, ((31.5 - across.hypot(down)).clamp(0.0, 1.0) * 255.0) as u8]
    })
}

/// Everything kept but a round bite out of it, towards its top left corner: a
/// mask with a hole.
fn bite() -> Bitmap {
    picture(64, 64, |x, y| {
        let (across, down) = (f64::from(x) + 0.5 - 20.0, f64::from(y) + 0.5 - 20.0);
        [255, 255, 255, if across.hypot(down) < 12.0 { 0 } else { 255 }]
    })
}

/// An orange ellipse with a soft edge, on nothing: an illustration the text
/// goes round.
fn vignette() -> Bitmap {
    picture(40, 40, |x, y| {
        let edge = ((f64::from(x) + 0.5 - 20.0) / 19.0).hypot((f64::from(y) + 0.5 - 20.0) / 12.0);
        [235, 140, 50, (((1.0 - edge) * 12.0).clamp(0.0, 1.0) * 255.0) as u8]
    })
}

/// A teal seal: a rounded square with a hard edge.
fn seal() -> Bitmap {
    picture(40, 40, |x, y| {
        let across = ((f64::from(x) + 0.5 - 20.0).abs() - 9.0).max(0.0);
        let down = ((f64::from(y) + 0.5 - 20.0).abs() - 9.0).max(0.0);
        [30, 150, 140, (((9.5 - across.hypot(down)) * 2.0).clamp(0.0, 1.0) * 255.0) as u8]
    })
}

/// The mean colour of a rectangle of a proof, and the mean of its alpha.
fn mean(bitmap: &Bitmap, from: (u32, u32), to: (u32, u32)) -> [f64; 4] {
    let mut sum = [0.0_f64; 4];
    let mut count = 0;
    for row in from.1..to.1.min(bitmap.height) {
        for column in from.0..to.0.min(bitmap.width) {
            let px = &bitmap.rgba[((row * bitmap.width + column) * 4) as usize..][..4];
            for channel in 0..4 {
                sum[channel] += f64::from(px[channel]);
            }
            count += 1;
        }
    }
    sum.map(|value| value / count.max(1) as f64)
}

/// How many pixels of a rectangle of a proof are dark: red, green and blue
/// all under `darkest`.
fn ink(bitmap: &Bitmap, from: (u32, u32), to: (u32, u32), darkest: u8) -> usize {
    let mut found = 0;
    for row in from.1..to.1.min(bitmap.height) {
        for column in from.0..to.0.min(bitmap.width) {
            let px = &bitmap.rgba[((row * bitmap.width + column) * 4) as usize..][..3];
            if px[0].max(px[1]).max(px[2]) < darkest {
                found += 1;
            }
        }
    }
    found
}

/// The sum of a colour's channels: how much darker one patch of a proof is
/// than another.
fn sum(color: [f64; 4]) -> f64 {
    color[0] + color[1] + color[2]
}

/// Whether two proofs are the same picture outside a rectangle of pixels:
/// the rectangle runs from `corner` to `past`, its far corner.
fn same_outside(one: &Bitmap, other: &Bitmap, corner: (u32, u32), past: (u32, u32)) -> bool {
    if (one.width, one.height, one.rgba.len()) != (other.width, other.height, other.rgba.len()) {
        return false;
    }
    (0..one.height).rev().all(|row| {
        (0..one.width).rev().all(|column| {
            let inside = column >= corner.0 && column < past.0 && row >= corner.1 && row < past.1;
            let at = ((row * one.width + column) * 4) as usize;
            inside || one.rgba[at..at + 4] == other.rgba[at..at + 4]
        })
    })
}

/// Where the proofs are written for another tool to look at, when asked.
fn samples() -> Option<PathBuf> {
    std::env::var_os("UZOR_HYBRID_SAMPLES").map(PathBuf::from)
}

fn write(name: &str, bytes: &[u8]) {
    if let Some(dir) = samples() {
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

/// The first sheet of a document as a proof of `scale` pixels a point,
/// decoded; what painting it found; and the document as a PDF.
fn made(project: &Project, bitmaps: &Bitmaps, scale: f64) -> (Bitmap, PaintReport, Vec<u8>) {
    let all = sheets(project).unwrap();
    let (png, report) = render::sheet_png(project, bitmaps, &all[0], scale, &PROOF, Some(render::WHITE)).unwrap();
    let (pdf, _) = render::pdf(project, bitmaps, &all, &PROOF).unwrap();
    (Bitmap::decode_png(&png).unwrap(), report, pdf)
}

/// A point of the collage's page, in points from its trim corner, as a pixel
/// of its proof at two pixels a point; the bleed comes before the page.
fn pt(x: f64, y: f64) -> (u32, u32) {
    (((x + 3.0) * 2.0) as u32, ((y + 3.0) * 2.0) as u32)
}

#[test]
fn a_collage_of_a_cut_out_a_masked_scene_and_text_that_flows_around_it() {
    let dir = scratch("acceptance-a");
    let mut project = Project::new("Collage A");
    let mut bitmaps = Bitmaps::default();
    // The originals, each from a file of its own, and two masks.
    let ball_file = imported(&dir, &mut project, &mut bitmaps, "ball", ball());
    imported(&dir, &mut project, &mut bitmaps, "scene", scene());
    imported(&dir, &mut project, &mut bitmaps, "stripes", stripes());
    imported(&dir, &mut project, &mut bitmaps, "disc", disc());
    imported(&dir, &mut project, &mut bitmaps, "bite", bite());
    project.set_kind("disc", AssetKind::Mask).unwrap();
    project.set_kind("bite", AssetKind::Mask).unwrap();
    // The cut-out is another asset that names its original, and the original's file is not rewritten.
    let came = std::fs::read(&ball_file).unwrap();
    project::cut_out(&dir, &mut project, &mut bitmaps, "ball-cut", "ball", "bite").unwrap();
    let cut = project.asset("ball-cut").unwrap();
    assert_eq!((cut.derived.as_ref().unwrap().from.as_str(), cut.derived.as_ref().unwrap().method), ("ball", Method::Cutout));
    assert_eq!(std::fs::read(dir.join(ASSET_DIR).join("ball.png")).unwrap(), came);
    // The scene's colour may be changed: the adjustment on the page asks for that.
    project.asset_mut("scene").unwrap().policy.allow_color_adjustments = true;
    project.styles.insert("title".into(), Style { size: Some(20.0), bold: Some(true), color: Some("#c8503c".into()), ..Style::default() });
    // The page starts from a master: a rule under the title.
    project.masters.push(Master {
        id: "base".into(),
        objects: vec![Object::new("rule", Content::Shape(ShapeContent { path: "M0 0 H100 V100 H0 Z".into(), viewbox: Some((100.0, 100.0)), fill: Some("#1a1a1a".into()) })).at(14.0, 46.0, 172.0, 1.0)],
    });
    let mut page = Page::new("p1", 200.0, 260.0);
    page.bleed = 3.0;
    page.safe = 5.0;
    page.background = Some("#fff8f2".into());
    page.master = Some("base".into());
    // The grain of the paper, over everything on the page.
    page.texture = Some(Texture { source: TextureSource::Grain { amount: 0.12, seed: 1 }, ..Texture::default() });

    // The cut-out: turned a little, a dark band around its own edge — the hole's too — and a soft shadow under it.
    let mut subject = Object::new("subject", Content::Image(Picture { asset: "ball-cut".into(), fit: Fit::Fit })).at(20.0, 56.0, 60.0, 60.0);
    subject.transform.rotation = -6.0;
    subject.shadows = vec![Shadow::soft("#000000a0", 3.0, 5.0, 6.0)];
    subject.outlines = vec![Outline { width: 2.0, color: "#1a1a1a".into(), inside: false, roughness: 0.0 }];
    subject.tags = vec!["subject".into()];
    // The scene: made grey by the adjustment above it, more of it showing towards its left edge, grain over it.
    let mut scene = Object::new("scene", Content::Image(Picture { asset: "scene".into(), fit: Fit::Stretch })).at(100.0, 160.0, 80.0, 54.0);
    scene.mask = Some(Mask::Gradient(GradientMask { from: (80.0, 0.0), to: (0.0, 0.0), stops: vec![(0.0, 0.0), (1.0, 1.0)] }));
    scene.texture = Some(Texture { source: TextureSource::Grain { amount: 0.3, seed: 3 }, ..Texture::default() });
    let grey_it = Object::new("grey-it", Content::Adjustment(Adjustment { saturation: 0.0, targets: Some(vec!["scene".into()]), ..Adjustment::default() })).at(0.0, 0.0, 1.0, 1.0);
    // The gem: stripes under a round mask, turned clockwise, a little see-through, a shadow inside its edge and a rough
    // band outside it, casting the light of the document.
    let mut gem = Object::new("gem", Content::Image(Picture { asset: "stripes".into(), fit: Fit::Stretch })).at(30.0, 176.0, 56.0, 56.0);
    gem.transform.rotation = 18.0;
    gem.mask = Some(Mask::Asset("disc".into()));
    gem.opacity = 0.9;
    gem.shadows = vec![Shadow { inner: true, ..Shadow::soft("#00000080", 0.0, 3.0, 3.0) }];
    gem.outlines = vec![Outline { width: 1.5, color: "#1a1a1a".into(), inside: false, roughness: 1.5 }];
    gem.lit = true;
    // A frame drawn inside a shape's path: a shape that fills nothing, in a group.
    let mut edge = Object::new("rim", Content::Shape(ShapeContent { path: "M0 0 H80 V54 H0 Z".into(), viewbox: None, fill: None })).at(0.0, 0.0, 80.0, 54.0);
    edge.outlines = vec![Outline { width: 1.5, color: "#c8503c".into(), inside: true, roughness: 0.0 }];
    let frame = Object::new("frame", Content::Group(GroupContent { children: vec![edge], ..Default::default() })).at(100.0, 160.0, 80.0, 54.0);
    // The text flows around the cut-out: its frame starts beside it.
    let body = Object::new(
        "body",
        Content::Text(TextContent {
            text: "Жил-был у бабушки серенький козлик. Вот как, вот как, серенький козлик. Бабушка козлика очень любила, вот как, вот как, \
                   очень любила. Вздумалось козлику в лес погуляти, вот как, вот как, в лес погуляти."
                .into(),
            wrap: vec!["subject".into()],
            style: TextStyle { size: 9.0, hyphen: Hyphen::Russian, line_height: Some(12.0), align: Align::Justify, ..TextStyle::default() },
            ..Default::default()
        }),
    )
    .at(12.0, 60.0, 176.0, 96.0);
    let title = Object::new("title", Content::Text(TextContent { text: "{title}A collage".into(), ..Default::default() })).at(14.0, 12.0, 150.0, 26.0);

    page.objects = vec![subject, scene, grey_it, gem, title, body, frame];
    project.pages.push(page);
    project.light = vec![Shadow::soft("#00000099", -2.0, 3.0, 8.0)];
    assert!(project.validate().is_ok(), "{:?}", project.validate().unwrap_err());
    // Nothing is missing, too small for its size, or overflowing: only transparency is told of.
    let report = preflight::check(&project, &bitmaps, 30.0).unwrap();
    assert!(report.issues.iter().all(|issue| matches!(issue.kind, preflight::IssueKind::Transparency { .. })), "{report}");
    let (bitmap, painted, pdf) = made(&project, &bitmaps, 2.0);
    assert_eq!(painted, PaintReport::default(), "{painted}");
    assert_eq!((bitmap.width, bitmap.height), (412, 532));
    write("collage-a.png", &bitmap.encode_png().unwrap());
    write("collage-a.pdf", &pdf);

    // The paper is under everything, with the grain of the page over it.
    let paper = mean(&bitmap, pt(6.0, 244.0), pt(14.0, 252.0));
    assert!(paper[..3].iter().all(|channel| *channel > 235.0), "{paper:?}");
    // What the page starts from: the master's rule, under the title.
    assert!(ink(&bitmap, pt(30.0, 46.2), pt(170.0, 46.8), 90) > 240, "no rule from the master");
    // The cut-out is there …
    let centre = mean(&bitmap, pt(50.0, 88.0), pt(56.0, 94.0));
    assert!(centre[0] > 180.0 && centre[2] < 90.0 && centre[3] == 255.0, "{centre:?}");
    // … with a dark band around its own edge, on every side …
    for (x, y) in [(79.4, 86.0), (20.6, 86.0), (50.0, 56.6), (50.0, 115.4)] {
        let band = mean(&bitmap, pt(x - 0.3, y - 0.3), pt(x + 0.3, y + 0.3));
        assert!(band[..3].iter().all(|channel| *channel < 110.0), "no band around the cut-out at ({x}, {y}): {band:?}");
    }
    // … and the band follows the mask: the hole the mask left in the ball shows the paper, with the band inside its edge.
    let (hole, band_hole, whole) = (
        mean(&bitmap, pt(37.2, 75.5), pt(38.2, 76.5)),
        mean(&bitmap, pt(47.4, 75.5), pt(48.4, 76.5)),
        mean(&bitmap, pt(61.8, 96.0), pt(62.8, 97.0)),
    );
    println!("cut-out: hole {hole:?}, band of the hole {band_hole:?}, whole {whole:?}");
    assert!(sum(hole) > 650.0, "the hole in the cut-out does not show the paper: {hole:?}");
    assert!(band_hole[..3].iter().all(|channel| *channel < 110.0), "no band around the hole: {band_hole:?}");
    assert!(whole[0] > 150.0 && whole[2] < 110.0, "the ball is not where the mask keeps it: {whole:?}");
    // … and a soft shadow under it, on the side the light is not.
    let (under, beyond) = (mean(&bitmap, pt(65.5, 113.5), pt(69.5, 117.5)), mean(&bitmap, pt(11.0, 83.0), pt(16.0, 88.0)));
    println!("cut-out: under {under:?}, beyond {beyond:?}, paper {paper:?}");
    assert!(sum(under) < sum(paper) - 120.0, "no shadow under the cut-out: {under:?}");
    assert!(sum(beyond) > sum(paper) - 45.0, "the shadow reaches the other side: {beyond:?}");
    // The gem is cut to its mask: the corner of its frame, outside the disc, is paper.
    let corner = mean(&bitmap, pt(31.5, 177.5), pt(33.0, 179.0));
    println!("gem: corner {corner:?}");
    assert!(corner[..3].iter().all(|channel| *channel > 226.0) && corner[0] - corner[2] < 19.0, "the gem is not cut to its mask: {corner:?}");
    // The stripes are turned clockwise: the band along the top has come down on the right and gone up on the left.
    let (blue, cream, band_cream, middle) = (
        mean(&bitmap, pt(49.75, 188.75), pt(50.25, 189.25)),
        mean(&bitmap, pt(65.75, 189.75), pt(66.25, 190.25)),
        mean(&bitmap, pt(62.75, 187.3), pt(63.75, 188.3)),
        mean(&bitmap, pt(57.5, 203.5), pt(58.5, 204.5)),
    );
    let (head, foot) = (mean(&bitmap, pt(57.5, 178.5), pt(58.5, 179.5)), mean(&bitmap, pt(57.5, 228.5), pt(58.5, 229.5)));
    println!("gem: blue {blue:?}, cream {cream:?}, band further in {band_cream:?}, middle {middle:?}, head {head:?}, foot {foot:?}");
    assert!(blue[0] < 90.0 && blue[2] > 120.0, "the gem is not turned clockwise: {blue:?}");
    assert!(cream[0] > 220.0 && cream[2] > 180.0 && cream[0] - cream[2] > 15.0, "the band of the gem is not where the turn puts it: {cream:?}");
    // A little see-through: its blue is the paper's lightness mixed in.
    assert!(middle[0] > 45.0 && middle[0] < 85.0 && middle[2] > 120.0, "the gem is not nine parts opaque: {middle:?}");
    // A shadow inside the edge, at its head and not at its foot.
    assert!(sum(head) < sum(band_cream) - 100.0, "no shadow inside the head of the gem: {head:?} {band_cream:?}");
    assert!((sum(foot) - sum(middle)).abs() < 40.0, "a shadow inside the foot of the gem: {foot:?} {middle:?}");
    // It casts the light of the document: the paper under it is darker than the paper over it.
    // Under the foot of the gem and over its head, past the band: the disc's foot is at 232 and its head at 176.
    let (below, above) = (mean(&bitmap, pt(56.0, 234.5), pt(60.0, 238.0)), mean(&bitmap, pt(56.0, 167.0), pt(60.0, 171.0)));
    println!("gem: paper below {below:?}, above {above:?}");
    assert!(sum(above) - sum(below) > 40.0, "the gem casts no shadow by the document's light: {above:?} {below:?}");
    // The scene: grey where the adjustment reaches it, and more of it showing towards its left edge.
    let (shown, hidden) = (mean(&bitmap, pt(104.0, 168.0), pt(112.0, 176.0)), mean(&bitmap, pt(170.0, 168.0), pt(177.0, 176.0)));
    println!("scene: shown {shown:?}, hidden {hidden:?}");
    assert!((shown[0] - shown[1]).abs() < 14.0 && (shown[1] - shown[2]).abs() < 14.0, "not grey: {shown:?}");
    assert!(sum(shown) < sum(paper) - 250.0, "the scene does not show: {shown:?}");
    assert!(sum(hidden) > sum(paper) - 90.0, "the scene shows where its mask hides it: {hidden:?}");
    // The frame drawn inside the shape's path.
    let rim = mean(&bitmap, pt(100.3, 170.0), pt(101.2, 180.0));
    assert!(rim[0] > 150.0 && rim[1] < 120.0 && rim[2] < 100.0, "{rim:?}");
    // The title in its named style: red.
    let (from, to) = (pt(14.0, 12.0), pt(164.0, 38.0));
    assert_eq!(ink(&bitmap, from, to, 90), 0, "the title is not in its style's colour");
    let mut red = 0;
    for row in from.1..to.1 {
        for column in from.0..to.0 {
            let px = &bitmap.rgba[((row * bitmap.width + column) * 4) as usize..][..3];
            if px[0] > 150 && px[1] < 120 && px[2] < 110 {
                red += 1;
            }
        }
    }
    assert!(red > 150, "no title: {red} red pixels");
    // The text flows around the cut-out: none of it over the ball, some beside it, and the full width below.
    assert_eq!(ink(&bitmap, pt(52.0, 66.5), pt(68.5, 104.5), 90), 0, "text over the cut-out");
    assert!(ink(&bitmap, pt(92.0, 60.0), pt(188.0, 98.0), 90) > 150, "no text beside the cut-out");
    assert!(ink(&bitmap, pt(12.0, 128.0), pt(80.0, 156.0), 90) > 40, "no text below the cut-out");
    // The PDF is one, with its text as text in fonts that are embedded …
    assert!(pdf.starts_with(b"%PDF"), "the PDF does not start as one");
    assert!(String::from_utf8_lossy(&pdf).contains("/FontFile2"), "no font is embedded in the PDF");

    // Objects are edited one at a time: the gem made fainter, and the scene not moved by it.
    let fainter = |project: &mut Project, opacity: f64| {
        patch::apply(project, &patch::Change::Set { owner: Some("p1".into()), id: "gem".into(), unset: Vec::new(), to: serde_json::json!({ "opacity": opacity }) }).unwrap();
    };
    fainter(&mut project, 0.3);
    let (translucent, _, _) = made(&project, &bitmaps, 2.0);
    let lighter = mean(&translucent, pt(57.5, 203.5), pt(58.5, 204.5));
    assert!(lighter[0] > middle[0] + 60.0, "the gem did not change: {lighter:?}");
    assert_eq!(mean(&translucent, pt(104.0, 168.0), pt(112.0, 176.0)), shown, "another object changed with the gem");
    fainter(&mut project, 0.9);

    // Saved and opened again, the document is the same document, and its proof the same proof; the originals are as they came.
    project.save(&dir).unwrap();
    let (again, again_bitmaps) = Project::open(&dir).unwrap();
    assert_eq!(again, project);
    assert_eq!(made(&again, &again_bitmaps, 2.0).0, bitmap, "the proof of the document opened again is not the proof it was saved from");
    assert_eq!(std::fs::read(dir.join(ASSET_DIR).join("ball.png")).unwrap(), came);
    assert_eq!((again.asset("ball").unwrap().sha256.as_str(), again.asset("ball").unwrap().derived.as_ref()), (sha256::hex(&came).as_str(), None));
    std::fs::remove_dir_all(&dir).unwrap();

    // … the one meant for print names its profile, and the proofs for a screen are a JPEG and a proof with its guides.
    let sheet = &sheets(&project).unwrap()[0];
    let (for_print, _) = render::pdf_x(&project, &bitmaps, std::slice::from_ref(sheet), &PROOF, &render::PdfXOptions::default()).unwrap();
    write("collage-a-x4.pdf", &for_print);
    let (jpg, _) = render::sheet_jpeg(&project, &bitmaps, sheet, 2.0, &PROOF, [255; 3]).unwrap();
    write("collage-a.jpg", &jpg);
    let (guides, _) = render::sheet_png(&project, &bitmaps, sheet, 2.0, &PaintOptions { guides: true, ..PROOF }, Some(render::WHITE)).unwrap();
    write("collage-a-guides.png", &guides);
}

#[test]
fn a_book_spread_of_two_pages_that_read_as_one() {
    let dir = scratch("acceptance-b");
    let mut project = presets::project("book-spread").unwrap();
    let mut bitmaps = Bitmaps::default();
    // Two pages of 200 × 260 mm, as this book is printed; the master's number goes to the foot of the larger page.
    let (page, depth) = (mm(200.0), mm(260.0));
    let bleed = mm(3.0);
    for each in &mut project.pages {
        each.width = page;
        each.height = depth;
    }
    project.masters[0].objects[0].place(Frame::new((page - 60.0) / 2.0, depth - mm(12.0), 60.0, 10.0));
    imported(&dir, &mut project, &mut bitmaps, "plate", picture(160, 120, |x, y| if x < 80 { [200, (60 + y / 4) as u8, 50, 255] } else { [50, (100 + y / 4) as u8, 200, 255] }));
    imported(&dir, &mut project, &mut bitmaps, "vignette", vignette());
    imported(&dir, &mut project, &mut bitmaps, "seal", seal());
    // The heading stands on the left page.
    project.pages[0].objects.push(Object::new("heading", Content::Text(TextContent { text: "{heading}Глава первая".into(), ..Default::default() })).at(30.0, 40.0, page - 60.0, 26.0));
    // What crosses the fold is the spread's, in its own points from the corner of the left page: the body, which
    // starts on the left page and goes on into the right one; two illustrations, one it goes round and one it goes
    // under; a picture across the fold, and what is said of it.
    let mut oval = Object::new("vignette", Content::Image(Picture { asset: "vignette".into(), fit: Fit::Stretch })).at(300.0, 150.0, 140.0, 140.0);
    oval.transform.rotation = -8.0;
    let mut stamp = Object::new("seal", Content::Image(Picture { asset: "seal".into(), fit: Fit::Stretch })).at(390.0, 240.0, 70.0, 70.0);
    stamp.transform.rotation = 12.0;
    project.spreads[0].objects = vec![
        Object::new("body", Content::Text(TextContent { text: PROSE.into(), next: Some("body-right".into()), wrap: vec!["vignette".into()], ..Default::default() })).at(30.0, 76.0, page - 60.0, 500.0),
        Object::new("body-right", Content::Text(TextContent::default())).at(page + 30.0, 76.0, page - 60.0, 500.0),
        oval,
        stamp,
        Object::new("plate", Content::Image(Picture { asset: "plate".into(), fit: Fit::Stretch })).at(page - 120.0, 606.0, 240.0, 84.0),
        Object::new("caption", Content::Text(TextContent { text: "{body}Поперёк сгиба".into(), ..Default::default() })).at(page - 75.0, 582.0, 200.0, 18.0),
    ];
    assert!(project.validate().is_ok(), "{:?}", project.validate().unwrap_err());

    let all = sheets(&project).unwrap();
    assert_eq!(all.len(), 1);
    let sheet = &all[0];
    // One sheet as wide as both pages and the bleed, with the fold in the middle of it.
    assert!((sheet.width - (2.0 * page + 2.0 * bleed)).abs() < 1e-9, "{}", sheet.width);
    assert!((spine_of(sheet, &project).unwrap().at - (bleed + page)).abs() < 1e-9);
    let (bitmap, painted, pdf) = made(&project, &bitmaps, 2.0);
    assert!(painted.text_overflow.is_empty() && painted.missing_assets.is_empty(), "{painted}");
    write("book-b.png", &bitmap.encode_png().unwrap());
    write("book-b.pdf", &pdf);
    let (for_print, _) = render::pdf_x(&project, &bitmaps, std::slice::from_ref(sheet), &PROOF, &render::PdfXOptions::default()).unwrap();
    write("book-b-x4.pdf", &for_print);
    // A point of the spread at two pixels a point, from the corner of the left page: its trim box starts after the bleed.
    let at = |x: f64, y: f64| (((x + bleed) * 2.0) as u32, ((y + bleed) * 2.0) as u32);
    let on = |origin: f64, x: f64, y: f64, width: f64, height: f64| ink(&bitmap, at(origin + x, y), at(origin + x + width, y + height), 200);
    // The heading on the left page; the body starts there, set in its style …
    assert!(on(0.0, 30.0, 40.0, page - 60.0, 26.0) > 500, "no heading");
    let (left, right) = (on(0.0, 30.0, 76.0, page - 60.0, 500.0), on(page, 30.0, 76.0, page - 60.0, 500.0));
    println!("book: body on the left {left}, on the right {right}");
    assert!(left > 50_000, "no body on the left page");
    // … and goes on in the right one, across the fold.
    assert!(right > 5_000 && right < left, "the body does not go on into the right page: {right} against {left}");
    // What each page starts from: its own number, at its foot.
    let (left_number, right_number) = (on(0.0, page / 2.0 - 30.0, depth - mm(12.0), 60.0, 11.0), on(page, page / 2.0 - 30.0, depth - mm(12.0), 60.0, 11.0));
    println!("book: number on the left {left_number}, on the right {right_number}");
    assert!(left_number > 20, "no number on the left page");
    assert!(right_number > 20, "no number on the right page");
    // The picture runs across the fold: red on one side of it, blue on the other.
    let (red, blue) = (mean(&bitmap, at(page - 10.0, 650.0), at(page - 5.0, 660.0)), mean(&bitmap, at(page + 5.0, 650.0), at(page + 10.0, 660.0)));
    assert!(red[0] > 150.0 && red[2] < 100.0 && blue[2] > 150.0 && blue[0] < 100.0, "{red:?} {blue:?}");
    // The first illustration is turned: an ellipse, orange, with the text going round what shows of it and not its box.
    let (oval_middle, in_its_box) = (mean(&bitmap, at(368.0, 218.0), at(372.0, 222.0)), on(0.0, 302.0, 152.0, 14.0, 12.0));
    println!("book: the vignette {oval_middle:?}, text in the corner of its box {in_its_box}");
    assert!(oval_middle[0] > 200.0 && oval_middle[1] > 110.0 && oval_middle[1] < 190.0 && oval_middle[2] < 110.0, "no illustration where the vignette stands: {oval_middle:?}");
    assert!(in_its_box > 10, "the text keeps clear of the box of the vignette, not of what shows of it");
    // The second lies over the first and over the text.
    let stamp = mean(&bitmap, at(423.0, 273.0), at(427.0, 277.0));
    assert!(stamp[1] > 110.0 && stamp[2] > 110.0 && stamp[0] < 90.0, "no seal over the vignette: {stamp:?}");
    // Preflight names the one text that sits on the fold, and no text that is where it should be.
    let report = preflight::check(&project, &bitmaps, 30.0).unwrap();
    let across: Vec<&str> = report.issues.iter().filter(|issue| matches!(issue.kind, preflight::IssueKind::InUnsafeArea { .. })).map(|issue| issue.object.as_str()).collect();
    println!("book: {report}");
    assert_eq!(across, ["caption"], "{report}");
    assert!(!report.issues.iter().any(|issue| matches!(issue.kind, preflight::IssueKind::TextOverflow)), "{report}");
    assert!(pdf.starts_with(b"%PDF"), "the PDF does not start as one");
    assert!(String::from_utf8_lossy(&pdf).contains("/FontFile2"), "no font is embedded in the PDF");
    // Saved and opened again, the same spread.
    project.save(&dir).unwrap();
    let (again, again_bitmaps) = Project::open(&dir).unwrap();
    assert_eq!(again, project);
    assert_eq!(made(&again, &again_bitmaps, 2.0).0, bitmap);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_document_is_changed_by_what_a_review_of_its_proof_says_and_brought_back() {
    // The reference: a dot on a red field, a busy middle, a blue one beside it.
    let reference = analyse::analyse(&picture(90, 60, |x, y| {
        if x < 30 {
            if (14..20).contains(&x) && (26..32).contains(&y) { [40, 5, 5, 255] } else { [220, 40, 30, 255] }
        } else if x < 60 {
            if (x + y) % 2 == 0 { [110, 110, 110, 255] } else { [140, 140, 140, 255] }
        } else {
            [100, 120, 170, 255]
        }
    }));
    let dir = scratch("acceptance-c");
    let mut project = presets::project("collage").unwrap();
    let mut bitmaps = Bitmaps::default();
    // The original: a portrait with what draws the eye in its middle.
    let portrait_file = imported(&dir, &mut project, &mut bitmaps, "portrait", picture(40, 40, |x, y| if (x as i32 - 20).pow(2) + (y as i32 - 20).pow(2) <= 64 { [30, 10, 10, 255] } else { [200, 190, 180, 255] }));
    let came = std::fs::read(&portrait_file).unwrap();
    let portrait = project.asset("portrait").unwrap().clone();
    let blank = made(&project, &bitmaps, 1.0).0;
    // Every step of the work is a change with a reverse, and a version is kept of each.
    let mut history = History::new();
    let add = |object: Object| patch::Change::Add { to: "p1".into(), object: serde_json::to_value(&object).unwrap(), before: None };
    let title = Object::new("title", Content::Text(TextContent { text: "{title}A title".into(), ..Default::default() })).at(40.0, 700.0, 300.0, 40.0);
    let subject = Object::new("subject", Content::Image(Picture { asset: "portrait".into(), fit: Fit::Fill })).at(395.0, 0.0, 200.0, 200.0);
    let mut ribbon = Object::new("ribbon", Content::Shape(ShapeContent { path: "M0 0 H260 V60 H0 Z".into(), viewbox: None, fill: Some("#c8503c".into()) })).at(300.0, 600.0, 260.0, 60.0);
    ribbon.transform.rotation = -3.0;
    ribbon.tags = vec!["decoration".into()];
    for object in [title, subject, ribbon] {
        history.apply(&mut project, add(object)).unwrap();
    }
    let (first, painted, pdf) = made(&project, &bitmaps, 1.0);
    assert_eq!(painted, PaintReport::default(), "{painted}");
    project.save_version(&dir, "the first proof").unwrap();
    write("iterative-c-first.png", &first.encode_png().unwrap());
    write("iterative-c-first.pdf", &pdf);

    // The picture is in the corner; the reference draws the eye elsewhere, and is lit from a side the document is not.
    let looked = review::review(&analyse::analyse(&first), &reference);
    assert!(looked.focal < 0.9 && looked.light < 0.9, "{looked}");
    let changes = review::advise(&project, &analyse::analyse(&first), &reference);
    assert_eq!(changes.iter().map(patch::Change::to_string).collect::<Vec<_>>(), ["set subject in p1: x, y", "document: light"], "{looked}");
    for change in changes {
        history.apply(&mut project, change).unwrap();
    }
    let (second, _, pdf) = made(&project, &bitmaps, 1.0);
    assert_ne!(first, second, "the changes moved nothing");
    let better = review::review(&analyse::analyse(&second), &reference);
    assert!(better.score > looked.score, "{looked}\n{better}");
    project.save_version(&dir, "after the review").unwrap();
    write("iterative-c-second.png", &second.encode_png().unwrap());
    write("iterative-c-second.pdf", &pdf);

    // Then the look of the decoration alone is changed: its colour, its shadows, its texture. Nothing else is touched.
    let (title_before, subject_before) = (project.object("p1", "title").unwrap().clone(), project.object("p1", "subject").unwrap().clone());
    let decoration = serde_json::json!({
        "fill": "#2f6f5e",
        "shadows": [Shadow::soft("#00000080", 2.0, 4.0, 5.0)],
        "texture": Texture { source: TextureSource::Grain { amount: 0.4, seed: 7 }, ..Texture::default() },
        "lit": true,
    });
    history.apply(&mut project, patch::Change::Set { owner: Some("p1".into()), id: "ribbon".into(), unset: Vec::new(), to: decoration }).unwrap();
    let (third, _, pdf) = made(&project, &bitmaps, 1.0);
    project.save_version(&dir, "the decoration, by the agent").unwrap();
    write("iterative-c-third.png", &third.encode_png().unwrap());
    write("iterative-c-third.pdf", &pdf);
    // The original is not replaced: its file, its record and its checksum are as they came, and nothing was made from it.
    assert_eq!(std::fs::read(&portrait_file).unwrap(), came);
    assert_eq!(std::fs::read(dir.join(ASSET_DIR).join("portrait.png")).unwrap(), came);
    assert_eq!(*project.asset("portrait").unwrap(), portrait);
    assert!(project.assets.iter().all(|asset| asset.derived.is_none()), "something was made from the original");
    // What was not edited keeps its place …
    assert_eq!(project.object("p1", "title").unwrap(), &title_before);
    assert_eq!(project.object("p1", "subject").unwrap(), &subject_before);
    // … and its pixels: outside the ribbon and what it casts, the proof is the proof it was.
    assert!(same_outside(&second, &third, (275, 575), (610, 700)), "the proof changed outside the decoration");
    let (was, now) = (mean(&second, (434, 634), (440, 640)), mean(&third, (434, 634), (440, 640)));
    println!("decoration: {was:?} then {now:?}");
    assert!(sum(now) < sum(was) - 30.0, "the decoration did not change: {was:?} {now:?}");
    // The differences between the versions are what was done, and no more.
    let versions = Project::versions(&dir).unwrap();
    assert_eq!(versions.len(), 3);
    let kept: Vec<Project> = versions.iter().map(|version| Project::open_version(&dir, &version.id).unwrap()).collect();
    assert_eq!(patch::diff(&kept[0], &kept[1]).unwrap().to_string(), "set subject in p1: x, y\ndocument: light\n");
    assert_eq!(patch::diff(&kept[1], &kept[2]).unwrap().to_string(), "set ribbon in p1: fill, lit, shadows, texture\n");
    assert_eq!(kept[2], project);
    // The version before is there to be read, and its proof is the proof it was kept from.
    assert_eq!(made(&kept[1], &bitmaps, 1.0).0, second);
    // Every change taken back brings the proofs back, pixel for pixel; made again, the same.
    let proof = |project: &Project| made(project, &bitmaps, 1.0).0;
    assert!(history.undo(&mut project).unwrap());
    assert_eq!(proof(&project), second, "taking the decoration's change back did not bring the second proof back");
    assert!(history.undo(&mut project).unwrap());
    assert!(history.undo(&mut project).unwrap());
    assert_eq!(proof(&project), first, "taking the review's changes back did not bring the first proof back");
    // The rest taken back, the document is the one it started from.
    while history.undo(&mut project).unwrap() {}
    assert!(history.is_empty());
    assert_eq!(proof(&project), blank, "taking every change back did not bring back the document it started from");
    // Made again, every step of it the same.
    while history.redo(&mut project).unwrap() {
        if history.len() == 3 {
            assert_eq!(proof(&project), first);
        }
        if history.len() == 5 {
            assert_eq!(proof(&project), second);
        }
    }
    assert_eq!(proof(&project), third);
    std::fs::remove_dir_all(&dir).unwrap();
}
