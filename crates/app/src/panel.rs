//! The Settings window, made of AppKit's own controls like in Apple's apps: pages in the
//! toolbar, names on the left and what each can be beside them. Taken over from Lens.
//! `settings` says what there is to set.

use std::cell::{Cell, RefCell};

use flume::Sender;
use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility as _, NSApplication, NSBitmapImageFileType, NSBackingStoreType, NSButton, NSColor, NSControl, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSGridCell, NSGridCellPlacement, NSGridRowAlignment,
    NSGridView, NSImage, NSImageSymbolConfiguration, NSLineBreakMode, NSPopUpButton, NSStackView, NSTextField, NSToolbar, NSToolbarDelegate, NSToolbarItem,
    NSView, NSWindow, NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

use crate::settings::Item;

#[derive(Clone, PartialEq)]
pub enum Control {
    /// One of these; `at` is chosen now. Some have a color.
    Values { names: Vec<&'static str>, at: Option<usize>, colors: Vec<u32> },
    /// On or off, with what it does when it's on.
    Check(&'static str, bool),
    /// Pressing it does something. `says` is shown beside it.
    Button { name: &'static str, says: &'static str },
}

#[derive(Clone, PartialEq)]
pub struct Row {
    pub item: Item,
    pub page: Page,
    pub name: &'static str,
    pub control: Control,
    pub about: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    General,
    Notifications,
}

impl Page {
    const ALL: [Self; 2] = [Self::General, Self::Notifications];

    fn name(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Notifications => "Notifications",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Notifications => "bell.badge",
        }
    }
}

/// As wide as the pages of Mail, so that the window only changes its height.
const WIDTH: f64 = 620.;
/// The names end here.
const NAMES: f64 = 190.;
const ABOUT: f64 = 350.;
const MARGIN: f64 = 20.;

define_class!(
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    struct Window;

    impl Window {
        /// Esc.
        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _: Option<&AnyObject>) {
            self.performClose(None);
        }
    }
);

struct Hears {
    did: Sender<(Item, usize)>,
    rows: RefCell<Vec<Row>>,
    page: Cell<Page>,
    window: Retained<Window>,
    /// The controls and texts of the page, in the order of its rows.
    made: RefCell<Vec<Made>>,
}

struct Made {
    row: Row,
    control: Retained<NSControl>,
    says: Option<Retained<NSTextField>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Hears]
    struct Hearer;

    unsafe impl NSObjectProtocol for Hearer {}

    unsafe impl NSToolbarDelegate for Hearer {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item(
            &self,
            _: &NSToolbar,
            id: &NSString,
            _: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.tab(id)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn usual(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            pages()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            pages()
        }

        #[unsafe(method_id(toolbarSelectableItemIdentifiers:))]
        fn selectable(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            pages()
        }
    }

    impl Hearer {
        #[unsafe(method(turn:))]
        fn turn(&self, item: &NSToolbarItem) {
            let id = item.itemIdentifier().to_string();
            if let Some(page) = Page::ALL.into_iter().find(|it| it.name() == id) {
                self.ivars().page.set(page);
                self.build(true);
            }
        }

        #[unsafe(method(pick:))]
        fn pick(&self, control: &NSControl) {
            let place = if let Some(menu) = control.downcast_ref::<NSPopUpButton>() {
                usize::try_from(menu.indexOfSelectedItem()).ok()
            } else {
                let button = control.downcast_ref::<NSButton>();
                button.map(|it| usize::from(it.state() == NSControlStateValueOn))
            };
            let row = self.row_of(control);
            let Some((row, place)) = row.zip(place) else { return };
            let _ = self.ivars().did.send((row.item, place));
        }
    }
);

fn pages() -> Retained<NSArray<NSString>> {
    let names = Page::ALL.map(|it| NSString::from_str(it.name()));
    NSArray::from_retained_slice(&names)
}

fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

/// A round spot of this color.
fn spot(color: u32) -> Option<Retained<NSImage>> {
    let part = |at: u32| f64::from(color >> at & 0xff) / 255.;
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.);
    let look = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &NSArray::from_retained_slice(&[color]),
    );
    symbol("circle.fill")?.imageWithSymbolConfiguration(&look)
}

impl Hearer {
    /// The button of a page.
    fn tab(&self, id: &NSString) -> Option<Retained<NSToolbarItem>> {
        let page = Page::ALL
            .into_iter()
            .find(|it| id.to_string() == it.name())?;
        let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), id);
        item.setLabel(id);
        item.setImage(symbol(page.icon()).as_deref());
        // SAFETY: the target has this method, and `Panel` keeps it.
        unsafe {
            item.setTarget(Some(self));
            item.setAction(Some(sel!(turn:)));
        }
        Some(item)
    }

    fn row_of(&self, control: &NSControl) -> Option<Row> {
        let made = self.ivars().made.borrow();
        let at = usize::try_from(control.tag()).ok()?;
        made.get(at).map(|it| it.row.clone())
    }

    /// Shows these. What was only set to something else keeps its place, and the keyboard.
    fn show(&self, rows: Vec<Row>) {
        let hears = self.ivars();
        hears.rows.replace(rows);
        let rows = hears.rows.borrow();
        let page = hears.page.get();
        let mut rows = rows.iter().filter(|it| it.page == page);
        let fits = hears
            .made
            .borrow_mut()
            .iter_mut()
            .all(|made| rows.next().is_some_and(|row| made.become_like(row)));
        if !fits || rows.next().is_some() {
            drop(rows);
            self.build(false);
        }
    }

    fn build(&self, animate: bool) {
        let main = self.mtm();
        let hears = self.ivars();
        let page = hears.page.get();
        let grid = NSGridView::gridViewWithNumberOfColumns_rows(2, 0, main);
        grid.setRowSpacing(5.);
        grid.setColumnSpacing(8.);
        grid.setRowAlignment(NSGridRowAlignment::FirstBaseline);
        let rows = hears.rows.borrow();
        let rows: Vec<_> = rows.iter().filter(|it| it.page == page).cloned().collect();
        let rows = rows.into_iter().enumerate();
        let made: Vec<_> = rows.map(|(at, row)| self.make(at, row, &grid)).collect();
        hears.made.replace(made);
        for (at, place) in [
            (0, NSGridCellPlacement::Trailing),
            (1, NSGridCellPlacement::Leading),
        ] {
            grid.columnAtIndex(at).setXPlacement(place);
        }
        grid.columnAtIndex(0).setWidth(NAMES);
        let size = grid.fittingSize();
        let height = size.height + 2. * MARGIN;
        let content = NSView::new(main);
        grid.setTranslatesAutoresizingMaskIntoConstraints(true);
        grid.setFrame(NSRect::new(NSPoint::new(MARGIN, MARGIN), size));
        let window = &hears.window;
        window.setTitle(&NSString::from_str(page.name()));
        if let Some(toolbar) = window.toolbar() {
            toolbar.setSelectedItemIdentifier(Some(&NSString::from_str(page.name())));
        }
        // It grows and shrinks at its lower edge.
        let old = window.frame();
        let mut new =
            window.frameRectForContentRect(NSRect::new(old.origin, NSSize::new(WIDTH, height)));
        new.origin = NSPoint::new(
            old.origin.x,
            old.origin.y + old.size.height - new.size.height,
        );
        window.setContentView(Some(&content));
        window.setFrame_display_animate(new, true, animate && window.isVisible());
        content.addSubview(&grid);
    }

    /// Adds a row to the page, and one below for what there is to say about it.
    fn make(&self, at: usize, row: Row, grid: &NSGridView) -> Made {
        let main = self.mtm();
        let text = |it: &str| NSTextField::labelWithString(&NSString::from_str(it), main);
        let small = |it: &NSTextField| {
            it.setFont(Some(&NSFont::systemFontOfSize(
                NSFont::smallSystemFontSize(),
            )));
            it.setTextColor(Some(&NSColor::secondaryLabelColor()));
        };
        let mut says = None;
        let control: Retained<NSControl> = match &row.control {
            Control::Values { .. } => {
                let menu = NSPopUpButton::initWithFrame_pullsDown(
                    NSPopUpButton::alloc(main),
                    NSRect::ZERO,
                    false,
                );
                // SAFETY: the target has this method, and `Panel` keeps it.
                unsafe {
                    menu.setTarget(Some(self));
                    menu.setAction(Some(sel!(pick:)));
                }
                menu.into_super().into_super()
            }
            Control::Check(name, _) => {
                let name = NSString::from_str(name);
                // SAFETY: as above.
                unsafe {
                    NSButton::checkboxWithTitle_target_action(
                        &name,
                        Some(self),
                        Some(sel!(pick:)),
                        main,
                    )
                }
                .into_super()
            }
            Control::Button { name, says: words } => {
                let name = NSString::from_str(name);
                // SAFETY: as above.
                let button = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &name,
                        Some(self),
                        Some(sel!(pick:)),
                        main,
                    )
                };
                if !words.is_empty() {
                    let label = text(words);
                    label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
                    says = Some(label);
                }
                button.into_super()
            }
        };
        control.setTag(at as isize);
        control.setAccessibilityLabel(Some(&NSString::from_str(row.name)));
        let name = match row.name {
            "" => text(""),
            name => text(&format!("{name}:")),
        };
        let place: Retained<NSView> = match &says {
            None => control.clone().into_super(),
            Some(says) => {
                let parts: [Retained<NSView>; 2] = [
                    says.clone().into_super().into_super(),
                    control.clone().into_super(),
                ];
                let parts = NSArray::from_retained_slice(&parts);
                NSStackView::stackViewWithViews(&parts, main).into_super()
            }
        };
        let line: [Retained<NSView>; 2] = [name.into_super().into_super(), place];
        grid.addRowWithViews(&NSArray::from_retained_slice(&line));
        if !row.about.is_empty() {
            let about =
                NSTextField::wrappingLabelWithString(&NSString::from_str(row.about), main);
            small(&about);
            about.setSelectable(false);
            about.setPreferredMaxLayoutWidth(ABOUT);
            let empty = NSGridCell::emptyContentView(main);
            let line: [Retained<NSView>; 2] = [empty, about.into_super().into_super()];
            grid.addRowWithViews(&NSArray::from_retained_slice(&line));
        }
        let last = grid.numberOfRows() - 1;
        grid.rowAtIndex(last).setBottomPadding(9.);
        let made = Made { row, control, says };
        made.set();
        made
    }
}

impl Made {
    /// Whether it could be made to show this row.
    fn become_like(&mut self, row: &Row) -> bool {
        if self.row == *row {
            return true;
        }
        let same = match (&self.row.control, &row.control) {
            (Control::Values { .. }, Control::Values { .. }) => true,
            (Control::Check(old, _), Control::Check(new, _)) => old == new,
            (
                Control::Button {
                    name: old,
                    says: had,
                    ..
                },
                Control::Button {
                    name: new,
                    says: has,
                    ..
                },
            ) => old == new && had.is_empty() == has.is_empty(),
            _ => false,
        };
        let old = &self.row;
        // Other words can need another number of lines.
        if !same || old.item != row.item || old.name != row.name || old.about != row.about {
            return false;
        }
        let old = std::mem::replace(&mut self.row, row.clone());
        if old.control != self.row.control {
            self.set();
        }
        true
    }

    /// Makes the control show what is set.
    fn set(&self) {
        match &self.row.control {
            Control::Values { names, at, colors } => {
                let Some(menu) = self.control.downcast_ref::<NSPopUpButton>() else {
                    return;
                };
                menu.removeAllItems();
                for (ix, name) in names.iter().enumerate() {
                    menu.addItemWithTitle(&NSString::from_str(name));
                    if let (Some(color), Some(item)) = (colors.get(ix), menu.lastItem()) {
                        item.setImage(spot(*color).as_deref());
                    }
                }
                menu.selectItemAtIndex(at.map_or(-1, |at| at as isize));
            }
            Control::Check(_, on) => {
                if let Some(button) = self.control.downcast_ref::<NSButton>() {
                    button.setState(match on {
                        true => NSControlStateValueOn,
                        false => NSControlStateValueOff,
                    });
                }
            }
            Control::Button { says, .. } => {
                if let Some(label) = &self.says {
                    label.setStringValue(&NSString::from_str(says));
                }
            }
        }
    }
}

pub struct Panel {
    hearer: Retained<Hearer>,
}

impl Panel {
    pub fn new(did: Sender<(Item, usize)>) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, 300.));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable;
        let window = Window::alloc(main).set_ivars(());
        // SAFETY: the initializer of its superclass, with the types that it takes.
        let window: Retained<Window> = unsafe {
            msg_send![
                super(window),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        // SAFETY: the panel keeps it, so it must not free itself.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);
        let hearer = Hearer::alloc(main).set_ivars(Hears {
            did,
            rows: RefCell::default(),
            page: Cell::new(Page::General),
            window: window.clone(),
            made: RefCell::default(),
        });
        // SAFETY: this is how every NSObject begins.
        let hearer: Retained<Hearer> = unsafe { msg_send![super(hearer), init] };
        let id = NSString::from_str("settings");
        let toolbar = NSToolbar::initWithIdentifier(NSToolbar::alloc(main), &id);
        toolbar.setDelegate(Some(ProtocolObject::from_ref(&*hearer)));
        toolbar.setAllowsUserCustomization(false);
        window.setToolbar(Some(&toolbar));
        window.center();
        Some(Self { hearer })
    }

    /// Brings the window to the front.
    pub fn open(&self) {
        if !crate::hidden() {
            self.hearer.ivars().window.makeKeyAndOrderFront(None);
        }
    }

    pub fn is_open(&self) -> bool {
        self.hearer.ivars().window.isVisible()
    }

    pub fn show(&self, rows: Vec<Row>) {
        self.hearer.show(rows);
    }

    /// Test hook: draws a page into a PNG file, without the window on screen.
    pub fn save_image(&self, page: Page, file: &str) {
        self.hearer.ivars().page.set(page);
        self.hearer.build(false);
        let Some(view) = self.hearer.ivars().window.contentView().and_then(|v| unsafe { v.superview() }) else { return };
        view.layoutSubtreeIfNeeded();
        let bounds = view.bounds();
        let Some(image) = view.bitmapImageRepForCachingDisplayInRect(bounds) else { return };
        view.cacheDisplayInRect_toBitmapImageRep(bounds, &image);
        // SAFETY: PNG takes no properties.
        let png = unsafe { image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
        match png.map(|png| std::fs::write(file, png.to_vec())) {
            Some(Ok(())) => log::info!("settings: saved {file}"),
            other => log::warn!("settings: saving {file}: {other:?}"),
        }
    }
}

/// The Settings window, if it's the one with the keyboard. GPUI knows only its own.
fn current() -> Option<Retained<Window>> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    app.keyWindow()?.downcast().ok()
}

pub fn close_current() -> bool {
    current().inspect(|w| w.performClose(None)).is_some()
}

pub fn minimize_current() -> bool {
    current().inspect(|w| w.performMiniaturize(None)).is_some()
}
