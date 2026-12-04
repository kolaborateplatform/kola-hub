//! Writes real command results as TypeScript, so the compiler can compare them with `ui/src/types.ts`.
//! `scripts/check-contract.sh` runs this with `KH_CONTRACT_OUT` set and then type checks the file.

use std::fmt::Write as _;
use std::fs;

use kh_clean::{SpellingGroup, Step, TargetType};
use kh_slides::{Command, Layout, PictureRef, Slide};
use serde::Serialize;

use crate::clean::xlsx_tests::{csv_rows, workbook};
use crate::projects::{self, tests::shell_with_project};
use crate::{backup, clean, design, slides};

const SOURCE: &str = "date,market,price\n12/11/2026,Central ,\"UGX 1,000\"\n14-Nov,central,\n\
12 Nov 2026,Central,500\n12 Nov 2026,Central,500\n13/11/2026,North,abc\n";
/// Types that live with the Annotate screen rather than in `ui/src/types.ts`.
const ANNOTATE_TYPES: &[&str] = &[
    "AnnotateSession",
    "FileColumns",
    "ExportedFile",
    "SetInfo",
    "QueueView",
    "RecordView",
    "ReviewInfo",
    "LabelsReport",
    "Agreement",
    "Decision",
    "DisagreementPage",
];
const PASSPHRASE: &str = "invented passphrase";

struct Samples {
    text: String,
    types: Vec<&'static str>,
    /// Types that live in a tool's own file: (module path, type).
    tool_types: Vec<(&'static str, &'static str)>,
}

impl Samples {
    fn add(&mut self, name: &str, ty: &'static str, value: &impl Serialize) {
        let json = serde_json::to_string(value).expect("json");
        writeln!(self.text, "export const {name}: {ty} = {json};").expect("write");
        let base = ty.trim_end_matches("[]");
        if !self.types.contains(&base) {
            self.types.push(base);
        }
    }

    /// Like `add`, for a type declared in `ui/src/screens/<tool>/types.ts`.
    fn add_from(
        &mut self,
        module: &'static str,
        name: &str,
        ty: &'static str,
        value: &impl Serialize,
    ) {
        let json = serde_json::to_string(value).expect("json");
        writeln!(self.text, "export const {name}: {ty} = {json};").expect("write");
        let base = ty.trim_end_matches("[]");
        if !self.tool_types.contains(&(module, base)) {
            self.tool_types.push((module, base));
        }
    }

    /// For a type whose name another tool's file also exports, so it is named by its module instead of imported.
    fn add_qualified(&mut self, name: &str, ty: &str, value: &impl Serialize) {
        let json = serde_json::to_string(value).expect("json");
        writeln!(self.text, "export const {name}: {ty} = {json};").expect("write");
    }

    fn finish(self) -> String {
        let (annotate, app): (Vec<&str>, Vec<&str>) = self
            .types
            .iter()
            .copied()
            .partition(|t| ANNOTATE_TYPES.contains(t));
        let mut head = format!(
            "import type {{ {} }} from \"./src/types.js\";\n\
             import type {{ {} }} from \"./src/screens/annotate/types.js\";\n",
            app.join(", "),
            annotate.join(", ")
        );
        for (module, ty) in &self.tool_types {
            writeln!(head, "import type {{ {ty} }} from \"./src/{module}\";").expect("write");
        }
        head + &self.text
    }
}

fn every_step() -> Vec<Step> {
    let column = || "market".to_owned();
    vec![
        Step::TrimSpaces { columns: None },
        Step::MakeDates {
            column: "date".to_owned(),
            day_first: true,
        },
        Step::TextToNumbers {
            column: "price".to_owned(),
        },
        Step::MergeSpellings {
            column: column(),
            groups: vec![SpellingGroup {
                canonical: "Central".to_owned(),
                variants: vec!["central".to_owned()],
            }],
        },
        Step::RemoveDuplicateRows,
        Step::RemoveEmptyRows,
        Step::RenameColumn {
            from: column(),
            to: "place".to_owned(),
        },
        Step::ChangeType {
            column: "price".to_owned(),
            to: TargetType::Number,
        },
    ]
}

fn project_samples(out: &mut Samples) {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("sales.csv"), SOURCE).expect("csv");
    fs::write(folder.path().join("other.csv"), "a\n1\n").expect("csv");
    fs::write(folder.path().join("notes.txt"), "n").expect("txt");
    let sheets = [("Prices", csv_rows(SOURCE)), ("Visits", csv_rows("a\n1\n"))];
    let extra: &[(&str, &[u8])] = &[("xl/vbaProject.bin", b"\x00")];
    fs::write(folder.path().join("book.xlsx"), workbook(&sheets, extra)).expect("xlsx");
    out.add("appInfo", "AppInfo", &projects::app_info());
    let offer = kh_update::Offer {
        version: "9.0.0".to_owned(),
        notes: "Invented notes".to_owned(),
        size: 1,
        downloaded: false,
    };
    let update = kh_update::UpdateStatus {
        supported: true,
        offer: Some(offer),
    };
    out.add("updateStatus", "UpdateStatus", &update);
    out.add(
        "settings",
        "Settings",
        &projects::settings_get(&shell).expect("settings"),
    );
    out.add("project", "ProjectView", &view);
    out.add(
        "recent",
        "RecentProject[]",
        &projects::projects_recent(&shell).expect("recent"),
    );
    let files = projects::files_list(&shell, &view.id).expect("files");
    out.add("files", "FileRow[]", &files);
    let id_of = |name: &str| {
        let row = files.iter().find(|f| f.name == name).expect("listed");
        row.id.clone()
    };
    projects::file_trash(&shell, &view.id, &id_of("notes.txt")).expect("trash");
    out.add(
        "trash",
        "TrashItem[]",
        &projects::trash_list(&shell, &view.id).expect("list"),
    );

    let archive = data.path().join("a.khbackup");
    let mut progress = Vec::new();
    let ids = std::slice::from_ref(&view.id);
    let created =
        backup::backup_create(&shell, ids, PASSPHRASE, &archive, &mut |p| progress.push(p))
            .expect("create");
    out.add("created", "CreateReport", &created);
    out.add("progress", "BackupProgress[]", &progress);
    let restored =
        backup::backup_restore(&archive, &data.path().join("out"), PASSPHRASE, &mut |_| {})
            .expect("restore");
    out.add("restored", "RestoreReport", &restored);
    let tested = backup::backup_test(&shell, &archive, PASSPHRASE).expect("test");
    out.add("tested", "TestReport", &tested);

    slides_samples(out, &shell, &view.id);
    design_samples(out, &shell, &view.id);
    clean_samples(
        out,
        &shell,
        &view.id,
        &id_of("sales.csv"),
        &id_of("other.csv"),
        &id_of("book.xlsx"),
    );
    annotate_samples(out, &shell, &view.id, &id_of("other.csv"), folder.path());
}

fn annotate_samples(
    out: &mut Samples,
    shell: &crate::Shell,
    project: &kh_store::ProjectId,
    file: &kh_store::FileId,
    folder: &std::path::Path,
) {
    use crate::annotate::{self as a, ExportFormat, ExportOptions};
    fs::write(
        folder.join("reviews.csv"),
        "id,comment\n1,Great\n2,Awful\n3,Fine\n",
    )
    .expect("csv");
    let reviews = crate::projects::files_list(shell, project)
        .expect("files")
        .into_iter()
        .find(|f| f.name == "reviews.csv")
        .expect("listed")
        .id;
    let session = a::annotate_open(shell, project).expect("open");
    let id = session.session_id.clone();
    out.add("annotateSession", "AnnotateSession", &session);
    out.add(
        "fileColumns",
        "FileColumns",
        &a::annotate_file_columns(shell, &id, file, None).expect("columns"),
    );
    let spec = a::tests::spec();
    let set = a::annotate_create_set(shell, &id, &reviews, None, 1, &spec).expect("set");
    out.add("annotateSet", "SetInfo", &set);
    out.add(
        "annotateSets",
        "SetInfo[]",
        &a::annotate_sets(shell, &id).expect("sets"),
    );
    a::annotate_label(shell, &id, set.id, 1).expect("label");
    out.add(
        "queue",
        "QueueView",
        &a::annotate_label(shell, &id, set.id, 2).expect("label"),
    );
    out.add(
        "records",
        "RecordView[]",
        &a::annotate_records(shell, &id, set.id, 0, 10).expect("records"),
    );
    let pack = folder.join("p.khpack");
    out.add(
        "exportedFile",
        "ExportedFile",
        &a::annotate_make_pack(shell, &id, set.id, &pack).expect("pack"),
    );
    let theirs = a::annotate_import_pack(shell, &id, &pack, "Ben").expect("import");
    a::annotate_label(shell, &id, theirs.id, 2).expect("label");
    let labels = folder.join("b.khlabels");
    a::annotate_save_labels(shell, &id, theirs.id, &labels).expect("labels");
    let report = a::annotate_load_labels(shell, &id, set.id, &labels).expect("load");
    out.add("labelsReport", "LabelsReport", &report);
    out.add(
        "reviews",
        "ReviewInfo[]",
        &a::annotate_reviews(shell, &id, set.id).expect("reviews"),
    );
    out.add(
        "agreement",
        "Agreement",
        &a::annotate_agreement(shell, &id, report.review_id).expect("agreement"),
    );
    let page = a::annotate_disagreements(shell, &id, report.review_id, 0, 50).expect("page");
    out.add("disagreements", "DisagreementPage", &page);
    out.add(
        "decision",
        "Decision",
        &a::annotate_decide(
            shell,
            &id,
            report.review_id,
            0,
            a::Choice::LabellerB,
            &[],
            "Ana",
        )
        .expect("decide"),
    );
    let options = ExportOptions {
        review: Some(report.review_id),
        keep_labeller: true,
        only_agreed: false,
    };
    a::annotate_export(
        shell,
        &id,
        set.id,
        ExportFormat::Jsonl,
        &options,
        &folder.join("x.jsonl"),
    )
    .expect("export");
    a::annotate_close(shell, &id).expect("close");
}

fn slides_samples(out: &mut Samples, shell: &crate::Shell, project: &kh_store::ProjectId) {
    const MODULE: &str = "screens/slides/types.js";
    let picture = crate::slides::tests::png(64, 48);
    let folder = shell.root_of(project).expect("root");
    fs::write(folder.join("stall.png"), picture).expect("png");
    let made = slides::slides_create(shell, project, "Market day").expect("create");
    out.add_from(MODULE, "deckFile", "SavedDeckFile", &made);
    let rows = slides::slides_list(shell, project).expect("list");
    out.add_from(MODULE, "deckRows", "DeckRow[]", &rows);
    let pptx = fs::File::create(folder.join("Stall.pptx")).expect("pptx");
    kh_slides::write_pptx(
        &kh_slides::Deck::new("Stall"),
        &kh_slides::Pictures::new(),
        pptx,
    )
    .expect("write pptx");
    let decks = slides::slides_list_powerpoint(shell, project).expect("powerpoint list");
    out.add_from(MODULE, "powerpointRows", "DeckRow[]", &decks);
    let imported = slides::slides_import_pptx(shell, project, &decks[0].id).expect("import");
    out.add_from(MODULE, "pptxImport", "PptxImportView", &imported);
    let pictures = slides::slides_list_pictures(shell, project).expect("pictures");
    out.add_from(MODULE, "pictureRows", "PictureRow[]", &pictures);
    let opened = slides::slides_open(shell, project, &made.id).expect("open");
    out.add_from(MODULE, "deckOpened", "DeckOpened", &opened);
    let id = opened.session_id;
    let commands = [
        Command::AddSlide {
            index: None,
            layout: Layout::Picture,
        },
        Command::AddSlide {
            index: Some(0),
            layout: Layout::Table,
        },
        Command::CopySlide { index: 0 },
        Command::InsertSlide {
            index: None,
            slide: Slide::default(),
        },
        Command::MoveSlide { from: 0, to: 1 },
        Command::SetTitle {
            title: "Market day 2".to_owned(),
        },
        Command::SetSlide {
            index: 0,
            slide: Slide {
                layout: Layout::TwoColumns,
                title: "Two lists".to_owned(),
                body: vec!["One".to_owned()],
                right: vec!["Two".to_owned()],
                table: vec![vec!["A".to_owned(), "B".to_owned()]],
                picture: Some(PictureRef {
                    id: "x".to_owned(),
                    alt: "y".to_owned(),
                }),
                notes: "n".to_owned(),
                ..Slide::default()
            },
        },
        Command::RemoveSlide { index: 1 },
    ];
    out.add_from(MODULE, "commands", "SlideCommand[]", &commands);
    for command in commands {
        slides::slides_apply(shell, &id, command).expect("apply");
    }
    let pic = pictures.first().expect("a picture");
    let state = slides::slides_add_picture(shell, &id, 0, &pic.id, "A stall").expect("add");
    out.add_from(MODULE, "deckState", "DeckState", &state);
    let data = slides::slides_picture_data(shell, &id, &pic.id).expect("picture data");
    out.add_from(MODULE, "slidePictureData", "PictureData", &data);
    slides::slides_undo(shell, &id).expect("undo");
    let redone = slides::slides_redo(shell, &id).expect("redo");
    out.add_from(MODULE, "deckRedone", "DeckState", &redone);
    let saved = slides::slides_save(shell, &id).expect("save");
    out.add_from(MODULE, "deckSaved", "SavedDeckFile", &saved);
    let export = slides::slides_export(shell, &id).expect("export");
    out.add_from(MODULE, "deckExport", "ExportView", &export);
    slides::slides_close(shell, &id).expect("close");
}

fn design_samples(out: &mut Samples, shell: &crate::Shell, project: &kh_store::ProjectId) {
    use kh_design::{
        Align, AlignEdge, AlignTo, Axis, Cap, Colour, Command, FillRule, Gradient, Item, ItemBody,
        ItemProps, Join, OrderTo, PageSize, Paint, PictureAdjust, PictureFit, Segment, Stop,
        Subpath,
    };
    const MODULE: &str = "screens/posters/types.js";
    let folder = shell.root_of(project).expect("root");
    fs::write(folder.join("logo.png"), crate::slides::tests::png(64, 48)).expect("png");
    fs::write(folder.join("names.csv"), "Name,Course\nAma,Sewing\n").expect("csv");
    fs::write(
        folder.join("mark.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#1a7f4b"/><text x="2" y="20">Hi</text></svg>"##,
    )
    .expect("svg");
    let made = design::design_create(shell, project, "Open day", kh_design::Template::Poster)
        .expect("create");
    out.add_from(MODULE, "designFile", "SavedDesignFile", &made);
    let rows = design::design_list(shell, project).expect("list");
    out.add_from(MODULE, "designRows", "DesignRow[]", &rows);
    let pictures = design::design_list_pictures(shell, project).expect("pictures");
    out.add_qualified(
        "designPictureRows",
        &format!("import(\"./src/{MODULE}\").PictureRow[]"),
        &pictures,
    );
    let opened = design::design_open(shell, project, &made.id).expect("open");
    out.add_from(MODULE, "designOpened", "DesignOpened", &opened);
    let id = opened.session_id;
    let item = |body| Item::new(0, [100, 100, 800, 400], body);
    let blend = Paint::Gradient(Gradient::Linear {
        angle: 900,
        stops: vec![
            Stop {
                offset: 0,
                color: Colour::Rgba {
                    r: 10,
                    g: 120,
                    b: 60,
                    a: 255,
                },
            },
            Stop {
                offset: 1000,
                color: Colour::White,
            },
        ],
    });
    let round_blend = Paint::Gradient(Gradient::Radial {
        cx: 500,
        cy: 500,
        radius: 700,
        stops: vec![
            Stop {
                offset: 0,
                color: Colour::Yellow,
            },
            Stop {
                offset: 1000,
                color: Colour::Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 128,
                },
            },
        ],
    });
    let shape = item(ItemBody::Path {
        fill: Some(blend.clone()),
        stroke: Some(Paint::Solid(Colour::Black)),
        stroke_width: 10,
        cap: Cap::Round,
        join: Join::Bevel,
        fill_rule: FillRule::Evenodd,
        subpaths: vec![Subpath {
            closed: true,
            start: [0, 0],
            segments: vec![
                Segment::Line([8000, 0]),
                Segment::Cubic([9000, 2000, 9000, 6000, 8000, 8000]),
            ],
        }],
    });
    let add = |item| Command::AddItem {
        item,
        page: None,
        parent: None,
    };
    let commands = [
        add(item(ItemBody::Text {
            text: "Hello".to_owned(),
            size: 200,
            bold: true,
            align: Align::Center,
            color: Colour::GreenDark,
        })),
        add(item(ItemBody::Rect {
            fill: Some(Paint::Solid(Colour::Yellow)),
            stroke: None,
            stroke_width: 0,
            join: Join::Round,
        })),
        add(item(ItemBody::Ellipse {
            fill: Some(round_blend),
            stroke: Some(Paint::Solid(Colour::Black)),
            stroke_width: 10,
        })),
        add(item(ItemBody::Line {
            color: Colour::Grey,
            stroke_width: 10,
            flip: true,
            reverse: true,
            cap: Cap::Square,
            from: Some(1),
            to: Some(2),
            start_arrow: true,
            end_arrow: true,
        })),
        add(item(ItemBody::Picture {
            picture_id: "x".to_owned(),
            alt: "y".to_owned(),
            fit: PictureFit::Cover,
            adjust: PictureAdjust {
                crop_left: 100,
                crop_top: 50,
                crop_right: 200,
                crop_bottom: 0,
                turn: 1,
                mirror: true,
                brightness: -20,
                contrast: 30,
                mono: true,
            },
        })),
        Command::AddItem {
            item: shape.clone(),
            page: Some(1),
            parent: Some(2),
        },
        Command::SetItem { id: 1, item: shape },
        Command::CopyItem { id: 1 },
        Command::CopyItems { ids: vec![1, 2] },
        Command::ConnectItems {
            from: 1,
            to: 2,
            start_arrow: false,
            end_arrow: true,
        },
        Command::OrderItem {
            id: 1,
            to: OrderTo::Back,
        },
        Command::OrderItems {
            ids: vec![1, 2],
            to: OrderTo::Forward,
        },
        Command::MoveItems {
            ids: vec![1, 2],
            dx: 10,
            dy: -10,
        },
        Command::RotateItems {
            ids: vec![1],
            by: 450,
        },
        Command::SetItemProps {
            ids: vec![1],
            props: ItemProps {
                name: Some("Logo".to_owned()),
                hidden: Some(true),
                locked: Some(false),
                rotation: Some(900),
            },
        },
        Command::GroupItems { ids: vec![1, 2] },
        Command::UngroupItems { ids: vec![6] },
        Command::CombineItems {
            ids: vec![1, 2],
            mode: kh_design::CombineMode::CutOut,
        },
        Command::OutlineItem { id: 1 },
        Command::AlignItems {
            ids: vec![1, 2],
            edge: AlignEdge::CenterX,
            to: AlignTo::Page,
        },
        Command::DistributeItems {
            ids: vec![1, 2, 3],
            axis: Axis::Horizontal,
        },
        Command::SetPage {
            page: Some(1),
            size: PageSize::A5,
            landscape: true,
            background: Colour::GreenLight,
            name: Some("Front".to_owned()),
        },
        Command::AddPage {
            after: None,
            size: PageSize::A4,
            landscape: false,
            background: Colour::White,
        },
        Command::DuplicatePage { page: 1 },
        Command::MovePage { page: 2, to: 0 },
        Command::RemovePage { page: 2 },
        Command::SetTitle {
            title: "Open day 2".to_owned(),
        },
        Command::RemoveItem { id: 1 },
        Command::RemoveItems { ids: vec![2, 3] },
    ];
    out.add_from(MODULE, "designCommands", "DesignCommand[]", &commands);
    let pic = pictures.first().expect("a picture");
    let state = design::design_add_picture(shell, &id, &pic.id, "A logo").expect("add");
    out.add_from(MODULE, "designState", "DesignState", &state);
    let shown = design::design_select_page(shell, &id, state.page).expect("select page");
    out.add_from(MODULE, "designPageShown", "DesignState", &shown);
    let drawings = design::design_list_drawings(shell, project).expect("drawings");
    out.add_qualified(
        "designDrawingRows",
        &format!("import(\"./src/{MODULE}\").PictureRow[]"),
        &drawings,
    );
    let drawing = drawings.first().expect("a drawing");
    let added = design::design_add_svg(shell, &id, &drawing.id).expect("add drawing");
    out.add_from(MODULE, "designSvgAdded", "DesignSvgAdded", &added);
    design::design_undo(shell, &id).expect("undo the drawing");
    let data = design::design_picture_data(shell, &id, &pic.id).expect("picture data");
    out.add_qualified(
        "designPictureData",
        &format!("import(\"./src/{MODULE}\").PictureData"),
        &data,
    );
    design::design_undo(shell, &id).expect("undo");
    let redone = design::design_redo(shell, &id).expect("redo");
    out.add_from(MODULE, "designRedone", "DesignState", &redone);
    let saved = design::design_save(shell, &id).expect("save");
    out.add_from(MODULE, "designSaved", "SavedDesignFile", &saved);
    let png = design::design_save_picture(
        shell,
        &id,
        &crate::docs_files::base64(&crate::slides::tests::png(4, 4)),
    )
    .expect("save picture");
    out.add_from(MODULE, "designPicture", "SavedDesignFile", &png);
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 20, 0, 30, 3];
    for channel in 1..=3u8 {
        jpeg.extend([channel, 0x11, 0]);
    }
    jpeg.extend([0xFF, 0xD9]);
    design::design_pdf_begin(shell, &id, 1).expect("pdf begin");
    let added =
        design::design_pdf_page(shell, &id, &crate::docs_files::base64(&jpeg)).expect("pdf page");
    out.add_qualified("designPdfPages", "number", &added);
    let pdf = design::design_pdf_finish(shell, &id).expect("pdf finish");
    out.add_from(MODULE, "designPdf", "SavedDesignFile", &pdf);
    design::design_pdf_cancel(shell, &id).expect("pdf cancel");
    let files = projects::files_list(shell, project).expect("files");
    let csv = files.iter().find(|f| f.name == "names.csv").expect("csv");
    let table = design::design_table(shell, project, &csv.id, None).expect("table");
    out.add_from(MODULE, "designTable", "DesignTable", &table);
    design::design_close(shell, &id).expect("close");
}

fn clean_samples(
    out: &mut Samples,
    shell: &crate::Shell,
    project: &kh_store::ProjectId,
    sales: &kh_store::FileId,
    other: &kh_store::FileId,
    book: &kh_store::FileId,
) {
    let session = clean::clean_open(shell, project, sales).expect("open");
    let id = session.session_id.clone();
    out.add("session", "CleanSession", &session);
    out.add(
        "profile",
        "Profile",
        &clean::clean_profile(shell, &id).expect("profile"),
    );
    out.add(
        "window",
        "CleanWindow",
        &clean::clean_window(shell, &id, 0, 10).expect("window"),
    );
    let groups = clean::clean_suggest_groups(shell, &id, "market").expect("groups");
    out.add("groups", "SpellingGroup[]", &groups);
    let steps = every_step();
    out.add("steps", "Step[]", &steps);
    let preview = clean::clean_preview(shell, &id, &steps[2], 0, 10).expect("preview");
    out.add("preview", "Preview", &preview);
    for step in steps.into_iter().take(3) {
        clean::clean_add_step(shell, &id, step).expect("step");
    }
    out.add(
        "state",
        "CleanState",
        &clean::clean_state(shell, &id).expect("state"),
    );
    out.add(
        "fixed",
        "CleanState",
        &clean::clean_fix_cell(shell, &id, 0, 2, "UGX 5").expect("fix"),
    );
    out.add(
        "saved",
        "CleanSaved",
        &clean::clean_save(shell, &id).expect("save"),
    );

    let second = clean::clean_open(shell, project, other).expect("other");
    let reuse = clean::clean_reuse(shell, &second.session_id, sales).expect("reuse");
    out.add("reuse", "ReuseResult", &reuse);
    clean::clean_close(shell, &second.session_id).expect("close");
    let workbook = clean::clean_open_sheet(shell, project, book, Some("Visits")).expect("book");
    out.add("workbook", "CleanSession", &workbook);
    out.add(
        "workbookSaved",
        "CleanSaved",
        &clean::clean_save(shell, &workbook.session_id).expect("save book"),
    );
    clean::clean_close(shell, &workbook.session_id).expect("close");
    let path = shell.root_of(project).expect("root").join("sales.csv");
    fs::write(path, "a\n1\n").expect("change columns");
    out.add(
        "blocked",
        "CleanSession",
        &clean::clean_open(shell, project, sales).expect("blocked"),
    );
}

#[test]
fn command_results_can_be_written_as_typescript() {
    let mut out = Samples {
        text: String::new(),
        types: Vec::new(),
        tool_types: Vec::new(),
    };
    project_samples(&mut out);
    let text = out.finish();
    assert!(text.contains("export const blocked"));
    if let Some(path) = std::env::var_os("KH_CONTRACT_OUT") {
        fs::write(path, text).expect("write contract samples");
    }
}
