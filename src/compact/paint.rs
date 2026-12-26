use super::*;

pub(super) struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    pub height: i32,
}
impl Canvas {
    pub fn new() -> Result<Self> {
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(Self {
            dc,
            bitmap: Default::default(),
            original: Default::default(),
            height: 0,
        })
    }
    pub fn resize(&mut self, w: i32, h: i32) -> Result<()> {
        unsafe {
            let display = GetDC(None);
            let bitmap = CreateCompatibleBitmap(display, w, h);
            ReleaseDC(None, display);
            if bitmap.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let prior = SelectObject(self.dc, bitmap.into());
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(prior);
            } else {
                self.original = prior;
            }
            self.bitmap = bitmap;
            self.height = h;
        }
        Ok(())
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.original.is_invalid() {
                SelectObject(self.dc, self.original);
            }
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
            let _ = DeleteDC(self.dc);
        }
    }
}

fn color(rgb: u32) -> COLORREF {
    COLORREF(rgb.swap_bytes() >> 8)
}
const FG: u32 = 0xf6f5ff;
const SUB: u32 = 0xc0c0dc;
const VIOLET: u32 = 0xa297ff;

fn icon(path: &str) -> Option<Icon> {
    if !shell::local_path(path) {
        return None;
    }
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            Default::default(),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as _,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    (result != 0 && !info.hIcon.is_invalid()).then(|| Icon(info.hIcon))
}

fn labels(dc: HDC, scale: f32) -> impl Fn(i32, i32, i32, i32, i32, u32, &str, DRAW_TEXT_FORMAT) {
    let px = move |n: i32| (n as f32 * scale).round() as i32;
    move |left, right, y, size, weight, rgb, value: &str, align| unsafe {
        // DrawTextW can dereference the buffer even when the optional reset label is empty.
        if value.is_empty() || right <= left {
            return;
        }
        let font = CreateFontW(
            -px(size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let prev = SelectObject(dc, font.into());
        SetTextColor(dc, color(rgb));
        let mut rect = RECT {
            left,
            top: px(y) - px(16),
            right,
            bottom: px(y) + px(16),
        };
        DrawTextW(
            dc,
            &mut value.encode_utf16().collect::<Vec<_>>(),
            &mut rect,
            align | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        SelectObject(dc, prev);
        let _ = DeleteObject(font.into());
    }
}

impl Dock {
    pub(super) fn shape(&self) -> Result<()> {
        unsafe {
            let shape = CreateRectRgn(0, 0, 0, 0);
            let h = self.canvas.height;
            let mut start = 0;
            for (i, &(_, _, end)) in self.slots.iter().enumerate() {
                if self.slots.get(i + 1).is_some_and(|s| s.1 == end) {
                    continue;
                }
                let r = CreateRoundRectRgn(start, 0, end + 1, h + 1, h, h);
                CombineRgn(Some(shape), Some(shape), Some(r), RGN_OR);
                let _ = DeleteObject(r.into());
                if let Some(next) = self.slots.get(i + 1) {
                    start = next.1;
                }
            }
            if SetWindowRgn(self.hwnd, Some(shape), true) == 0 {
                let _ = DeleteObject(shape.into());
                return Err(windows::core::Error::from_thread());
            }
        }
        Ok(())
    }
    pub(super) fn draw(&mut self) {
        let dc = self.canvas.dc;
        let h = self.canvas.height;
        let scale = self.scale;
        let px = |n: i32| (n as f32 * scale).round() as i32;
        let fill = |left, top, right, bottom, rgb| unsafe {
            SetDCBrushColor(dc, color(rgb));
            FillRect(
                dc,
                &RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
        };
        let text = labels(dc, scale);
        let now = unsafe { GetLocalTime() };
        unsafe {
            SetBkMode(dc, TRANSPARENT);
        }
        fill(0, 0, self.width, h, 0x1b1b2e);
        let cursor = shell::cursor();
        let mut frame = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut frame) }.is_ok()
            && (cursor.y < frame.top
                || cursor.y >= frame.bottom
                || cursor.x < frame.left
                || cursor.x >= frame.right)
        {
            self.hover = None;
            self.preview = None;
        }
        let front = shell::foreground();
        for &(action, x, right) in &self.slots {
            let cx = (x + right) / 2;
            if self.hover == Some(action) {
                fill(x, 0, right, h, 0x423e63);
            }
            match action {
                Action::Start => {
                    for dx in [-10, 1] {
                        for dy in [11, 22] {
                            fill(cx + px(dx), px(dy), cx + px(dx + 9), px(dy + 9), FG);
                        }
                    }
                }
                Action::App(i) => {
                    let app = &self.items[i];
                    let active = app.windows.iter().any(|&n| self.apps[n].handle == front);
                    let target = self
                        .pins
                        .get(i)
                        .map_or(app.path.as_str(), |(_, t)| t.as_str());
                    if let Some(img) = self
                        .icons
                        .entry(app.path.clone())
                        .or_insert_with(|| icon(target).or_else(|| icon(&app.path)))
                    {
                        unsafe {
                            let _ = DrawIconEx(
                                dc,
                                cx - px(13),
                                px(7),
                                img.0,
                                px(26),
                                px(26),
                                0,
                                None,
                                DI_NORMAL,
                            );
                        }
                    } else {
                        let name = app
                            .windows
                            .first()
                            .map_or("•", |&n| self.apps[n].title.as_str());
                        text(
                            x,
                            right,
                            20,
                            16,
                            600,
                            FG,
                            &name.chars().take(1).collect::<String>(),
                            DT_CENTER,
                        );
                    }
                    if !app.windows.is_empty() {
                        let half = px(if active { 8 } else { 3 });
                        fill(
                            cx - half,
                            px(36),
                            cx + half,
                            px(38),
                            if active { VIOLET } else { SUB },
                        );
                    }
                }
                Action::Media => {
                    text(x, x + px(42), 21, 16, 600, SUB, "◀◀", DT_CENTER);
                    text(x + px(42), x + px(82), 21, 16, 600, FG, "▶Ⅱ", DT_CENTER);
                    text(x + px(82), right, 21, 16, 600, SUB, "▶▶", DT_CENTER);
                }
                Action::Clock => {
                    text(
                        x,
                        right,
                        14,
                        17,
                        600,
                        FG,
                        &format!("{:02}:{:02}", now.wHour, now.wMinute),
                        DT_CENTER,
                    );
                    text(
                        x,
                        right,
                        30,
                        11,
                        400,
                        SUB,
                        &format!("{:02}.{:02}.{}", now.wDay, now.wMonth, now.wYear),
                        DT_CENTER,
                    );
                }
                Action::Menu => text(x, right, 20, 15, 600, FG, "•••", DT_CENTER),
                Action::Stats | Action::Limits => {
                    let stats = action == Action::Stats;
                    let labels = if stats {
                        ["CPU", "RAM"]
                    } else {
                        ["ChatGPT", "Неделя"]
                    };
                    for (n, title) in labels.into_iter().enumerate() {
                        let y = if n == 0 { 13 } else { 29 };
                        let pct = if stats {
                            if n == 0 {
                                self.cpu
                            } else {
                                Some(self.ram as f32)
                            }
                        } else {
                            self.usage
                                .as_ref()
                                .and_then(|c| c.meters.get(n))
                                .and_then(|m| m.percent)
                        };
                        let start = x + px(if stats { 42 } else { 65 });
                        let end = right - px(44);
                        text(x + px(12), start - px(2), y, 11, 600, FG, title, DT_LEFT);
                        let value = pct.map_or_else(|| "—".into(), |v| format!("{v:.0}%"));
                        text(end, right - px(10), y, 11, 600, FG, &value, DT_RIGHT);
                        fill(start, px(y - 2), end, px(y + 2), 0x403f58);
                        if let Some(v) = pct {
                            let col = if v >= 90. {
                                0xff7c86
                            } else if v >= 75. {
                                0xf3b65e
                            } else if n == 0 {
                                VIOLET
                            } else {
                                0x5de4cb
                            };
                            fill(
                                start,
                                px(y - 2),
                                start
                                    + ((end - start) as f32 * v.clamp(0., 100.) / 100.).round()
                                        as i32,
                                px(y + 2),
                                col,
                            );
                        }
                    }
                }
            }
        }
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

pub(super) struct Preview {
    hwnd: HWND,
    _image: Option<shell::Thumbnail>,
    _canvas: Canvas,
}
impl Drop for Preview {
    fn drop(&mut self) {
        self._image.take();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
impl Preview {
    pub fn show(dock: &Dock, action: Action) -> Result<Self> {
        let Some(&(_, left, right)) = dock.slots.iter().find(|s| s.0 == action) else {
            return Err(windows::core::Error::from(E_INVALIDARG));
        };
        let item = if let Action::App(i) = action {
            dock.items.get(i)
        } else {
            None
        };
        let app = item
            .and_then(|v| v.windows.first())
            .and_then(|&n| dock.apps.get(n));
        let title = app
            .map(|a| a.title.as_str())
            .or_else(|| std::path::Path::new(&item?.path).file_stem()?.to_str())
            .unwrap_or("Лимиты ChatGPT");
        let (w, h) = if action == Action::Limits {
            (310, 148)
        } else if app.is_some() {
            (250, 168)
        } else {
            (160, 36)
        };
        let width = dock.px(w).min(unsafe { GetSystemMetrics(SM_CXSCREEN) });
        let height = dock.px(h);
        let mut canvas = Canvas::new()?;
        canvas.resize(width, height)?;
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(dock.hwnd, &mut r)?;
            let x = (r.left + (left + right) / 2 - width / 2)
                .clamp(0, (GetSystemMetrics(SM_CXSCREEN) - width).max(0));
            let y = if dock.prefs.top {
                r.bottom + dock.px(8)
            } else {
                r.top - height - dock.px(8)
            };
            let dc = canvas.dc;
            SetDCBrushColor(dc, color(0x1b1b2e));
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
            SetBkMode(dc, TRANSPARENT);
            let text = labels(dc, dock.scale);
            let pad = dock.px(16);
            if action == Action::Limits {
                text(pad, width - pad, 23, 16, 600, FG, title, DT_LEFT);
                text(pad, width - pad, 23, 12, 400, VIOLET, "Codex", DT_RIGHT);
                if let Some(card) = &dock.usage {
                    for (n, m) in card.meters.iter().take(2).enumerate() {
                        let y = 53 + n as i32 * 46;
                        text(pad, width - pad, y, 13, 500, SUB, &m.label, DT_LEFT);
                        text(pad, width - pad, y, 15, 600, FG, &m.value, DT_RIGHT);
                        let reset = m.remaining(chrono::Utc::now());
                        text(pad, width - pad, y, 12, 400, SUB, &reset, DT_CENTER);
                        let value = m.percent.unwrap_or_default();
                        let x = pad + ((width - 2 * pad) as f32 * value / 100.) as i32;
                        let shade = if value >= 90. {
                            0xff7c86
                        } else if value >= 75. {
                            0xf3b65e
                        } else {
                            VIOLET
                        };
                        for (right, tone) in [(width - pad, 0x44435a), (x, shade)] {
                            SetDCBrushColor(dc, color(tone));
                            FillRect(
                                dc,
                                &RECT {
                                    left: pad,
                                    top: dock.px(y + 14),
                                    right,
                                    bottom: dock.px(y + 20),
                                },
                                HBRUSH(GetStockObject(DC_BRUSH).0),
                            );
                        }
                    }
                } else {
                    text(
                        pad,
                        width - pad,
                        67,
                        14,
                        500,
                        FG,
                        "Пока нет данных Codex",
                        DT_LEFT,
                    );
                    text(
                        pad,
                        width - pad,
                        96,
                        12,
                        400,
                        SUB,
                        "Откройте сеанс Codex на этом ПК.",
                        DT_LEFT,
                    );
                }
            } else if app.is_none() {
                text(pad, width - pad, 17, 13, 500, FG, title, DT_CENTER);
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                w!("VelaDock.Compact"),
                w!(""),
                WS_POPUP,
                x,
                y,
                width,
                height,
                Some(dock.hwnd),
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let mut view = Self {
                hwnd,
                _canvas: canvas,
                _image: None,
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, dc.0 as _);
            let (width, height) = if let Some(app) = app {
                let mut image = shell::Thumbnail::register(hwnd, app.handle)?;
                let (w, h) = image.fitted_size(width - 2, height - 2);
                let left = (r.left + (left + right) / 2 - (w + 2) / 2)
                    .clamp(0, (GetSystemMetrics(SM_CXSCREEN) - w - 2).max(0));
                let top = if dock.prefs.top {
                    y
                } else {
                    r.top - h - 2 - dock.px(8)
                };
                SetWindowPos(
                    hwnd,
                    None,
                    left,
                    top,
                    w + 2,
                    h + 2,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )?;
                image.update(
                    RECT {
                        left: 1,
                        top: 1,
                        right: w + 1,
                        bottom: h + 1,
                    },
                    255,
                )?;
                view._image = Some(image);
                (w + 2, h + 2)
            } else {
                (width, height)
            };
            let radius = if app.is_some() {
                dock.px(12)
            } else {
                dock.px(24)
            };
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius);
            if SetWindowRgn(hwnd, Some(region), false) == 0 {
                let _ = DeleteObject(region.into());
            }
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(view)
        }
    }
}
