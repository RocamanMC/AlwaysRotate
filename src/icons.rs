use egui::{Color32, Painter, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Refresh,
    Settings,
    Minimize,
    Maximize,
    Restore,
    Close,
    RotateCW,
    RotateCCW,
    Pin,
    Interact,
    Ghost,
    Fit,
    Fill,
    ZenWindow,
    Fullscreen,
    ExitFullscreen,
    BubbleMenu,
    ChevronDown,
    ChevronRight,
    DragGrip,
    WindowFallback,
}

/// Dibuja un icono geométrico/pixel-clean centrado dentro de `rect` con tamaño `size`.
pub fn draw(painter: &Painter, rect: Rect, icon: Icon, size: f32, color: Color32) {
    draw_styled(
        painter,
        rect,
        icon,
        size,
        color,
        Color32::from_rgba_unmultiplied(10, 12, 14, 235),
        false,
    );
}

/// Igual que `draw`, pero permite adaptar el color de recorte interior y el redondeo al estilo activo.
pub fn draw_styled(
    painter: &Painter,
    rect: Rect,
    icon: Icon,
    size: f32,
    color: Color32,
    cutout: Color32,
    rounded: bool,
) {
    let c = rect.center();
    let r = size * 0.5;
    let stroke = Stroke::new((size * 0.11).clamp(1.1, 1.8), color);
    let box_round = if rounded {
        Rounding::same(1.6)
    } else {
        Rounding::ZERO
    };

    match icon {
        Icon::Minimize => {
            painter.line_segment(
                [Pos2::new(c.x - r * 0.72, c.y + 0.5), Pos2::new(c.x + r * 0.72, c.y + 0.5)],
                stroke,
            );
        }
        Icon::Maximize => {
            let box_rect = Rect::from_center_size(c, Vec2::splat(size * 0.68));
            painter.rect_stroke(box_rect, box_round, stroke);
        }
        Icon::Restore => {
            let front = Rect::from_center_size(c + Vec2::new(-r * 0.16, r * 0.16), Vec2::splat(size * 0.52));
            let back_r = Rect::from_center_size(c + Vec2::new(r * 0.16, -r * 0.16), Vec2::splat(size * 0.52));
            painter.line_segment([back_r.left_top(), back_r.right_top()], stroke);
            painter.line_segment([back_r.right_top(), back_r.right_bottom()], stroke);
            painter.line_segment([back_r.left_top(), Pos2::new(back_r.left(), front.top())], stroke);
            painter.line_segment([Pos2::new(front.right(), back_r.bottom()), back_r.right_bottom()], stroke);
            painter.rect_stroke(front, Rounding::ZERO, stroke);
        }
        Icon::Close => {
            let d = r * 0.62;
            painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], stroke);
        }
        Icon::Refresh => {
            let rad = r * 0.68;
            let pts: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let a = -PI * 0.35 + (i as f32 / 14.0) * (PI * 1.55);
                    Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad)
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + (-PI * 0.35_f32).cos() * rad, c.y + (-PI * 0.35_f32).sin() * rad);
            painter.add(Shape::convex_polygon(
                vec![
                    tip + Vec2::new(r * 0.18, r * 0.12),
                    tip + Vec2::new(-r * 0.42, -r * 0.08),
                    tip + Vec2::new(r * 0.06, -r * 0.42),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::RotateCW => {
            let rad = r * 0.62;
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = -PI * 0.25 + (i as f32 / 12.0) * (PI * 1.35);
                    Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad)
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + (-PI * 0.25_f32).cos() * rad, c.y + (-PI * 0.25_f32).sin() * rad);
            painter.add(Shape::convex_polygon(
                vec![
                    tip + Vec2::new(r * 0.22, r * 0.22),
                    tip + Vec2::new(-r * 0.36, -r * 0.05),
                    tip + Vec2::new(r * 0.14, -r * 0.36),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::RotateCCW => {
            let rad = r * 0.62;
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = -PI * 0.75 - (i as f32 / 12.0) * (PI * 1.35);
                    Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad)
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + (-PI * 0.75_f32).cos() * rad, c.y + (-PI * 0.75_f32).sin() * rad);
            painter.add(Shape::convex_polygon(
                vec![
                    tip + Vec2::new(-r * 0.22, r * 0.22),
                    tip + Vec2::new(r * 0.36, -r * 0.05),
                    tip + Vec2::new(-r * 0.14, -r * 0.36),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Settings => {
            let outer = r * 0.78;
            let inner = r * 0.56;
            for i in 0..8 {
                let a = i as f32 * (PI / 4.0);
                let p0 = Pos2::new(c.x + a.cos() * inner * 0.85, c.y + a.sin() * inner * 0.85);
                let p1 = Pos2::new(c.x + a.cos() * outer, c.y + a.sin() * outer);
                painter.line_segment([p0, p1], Stroke::new((size * 0.18).clamp(1.8, 3.0), color));
            }
            painter.circle_filled(c, inner * 0.92, color);
            // Hueco central usando el fondo del botón actual
            painter.circle_filled(c, r * 0.28, cutout);
            painter.circle_stroke(c, r * 0.28, Stroke::new(1.0_f32, color));
        }
        Icon::Pin => {
            // Chincheta estilizada retro
            painter.rect_filled(
                Rect::from_center_size(c + Vec2::new(0.0, -r * 0.56), Vec2::new(r * 0.96, r * 0.28)),
                Rounding::ZERO,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(c + Vec2::new(0.0, -r * 0.16), Vec2::new(r * 0.56, r * 0.56)),
                Rounding::ZERO,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(c + Vec2::new(0.0, r * 0.18), Vec2::new(r * 1.15, r * 0.22)),
                Rounding::ZERO,
                color,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y + r * 0.28), Pos2::new(c.x, c.y + r * 0.84)],
                Stroke::new((size * 0.13).clamp(1.3, 2.0), color),
            );
        }
        Icon::Interact => {
            // Flecha cursor limpia
            let pts = vec![
                Pos2::new(c.x - r * 0.42, c.y - r * 0.72),
                Pos2::new(c.x - r * 0.42, c.y + r * 0.58),
                Pos2::new(c.x - r * 0.08, c.y + r * 0.24),
                Pos2::new(c.x + r * 0.22, c.y + r * 0.74),
                Pos2::new(c.x + r * 0.44, c.y + r * 0.62),
                Pos2::new(c.x + r * 0.14, c.y + r * 0.12),
                Pos2::new(c.x + r * 0.58, c.y + r * 0.12),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Ghost => {
            // Fantasma pixel-retro (inspirado en el estilo del asset kit)
            let w = size * 0.74;
            let h = size * 0.78;
            let top = c.y - h * 0.5;
            let left = c.x - w * 0.5;
            let body = vec![
                Pos2::new(left + w * 0.2, top),
                Pos2::new(left + w * 0.8, top),
                Pos2::new(left + w, top + h * 0.26),
                Pos2::new(left + w, top + h),
                Pos2::new(left + w * 0.78, top + h * 0.78),
                Pos2::new(left + w * 0.5, top + h),
                Pos2::new(left + w * 0.22, top + h * 0.78),
                Pos2::new(left, top + h),
                Pos2::new(left, top + h * 0.26),
            ];
            painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
            if rounded {
                painter.circle_filled(Pos2::new(c.x - w * 0.18, c.y - h * 0.08), size * 0.08, cutout);
                painter.circle_filled(Pos2::new(c.x + w * 0.18, c.y - h * 0.08), size * 0.08, cutout);
            } else {
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - w * 0.18, c.y - h * 0.08), Vec2::splat(size * 0.14)),
                    Rounding::ZERO,
                    cutout,
                );
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + w * 0.18, c.y - h * 0.08), Vec2::splat(size * 0.14)),
                    Rounding::ZERO,
                    cutout,
                );
            }
        }
        Icon::Fit => {
            // Auto-ajustar: marco exterior + rectángulo interior
            let outer = Rect::from_center_size(c, Vec2::new(size * 0.82, size * 0.64));
            painter.rect_stroke(outer, box_round, stroke);
            let inner = Rect::from_center_size(c, Vec2::new(size * 0.36, size * 0.42));
            painter.rect_filled(inner, box_round, color);
        }
        Icon::Fill => {
            // Rellenar sin bandas: 2 flechas opuestas diagonales
            let d = r * 0.62;
            painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d * 0.25, c.y - d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d, c.y - d * 0.25)], stroke);
            painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x - d * 0.25, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x - d, c.y + d * 0.25)], stroke);
        }
        Icon::ZenWindow => {
            // Ventana limpia con barra superior
            let wr = Rect::from_center_size(c, Vec2::new(size * 0.82, size * 0.68));
            painter.rect_stroke(wr, box_round, stroke);
            painter.rect_filled(
                Rect::from_min_max(wr.left_top(), Pos2::new(wr.right(), wr.top() + size * 0.18)),
                box_round,
                color,
            );
        }
        Icon::Fullscreen => {
            let d = r * 0.68;
            let k = r * 0.34;
            // 4 esquinas exteriores
            painter.line_segment([Pos2::new(c.x - d, c.y - d + k), Pos2::new(c.x - d, c.y - d)], stroke);
            painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x - d + k, c.y - d)], stroke);

            painter.line_segment([Pos2::new(c.x + d - k, c.y - d), Pos2::new(c.x + d, c.y - d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d, c.y - d + k)], stroke);

            painter.line_segment([Pos2::new(c.x - d, c.y + d - k), Pos2::new(c.x - d, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x - d + k, c.y + d)], stroke);

            painter.line_segment([Pos2::new(c.x + d - k, c.y + d), Pos2::new(c.x + d, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y + d), Pos2::new(c.x + d, c.y + d - k)], stroke);
        }
        Icon::ExitFullscreen => {
            let d = r * 0.68;
            let m = r * 0.24;
            painter.line_segment([Pos2::new(c.x - d, c.y - m), Pos2::new(c.x - m, c.y - m)], stroke);
            painter.line_segment([Pos2::new(c.x - m, c.y - m), Pos2::new(c.x - m, c.y - d)], stroke);

            painter.line_segment([Pos2::new(c.x + m, c.y - d), Pos2::new(c.x + m, c.y - m)], stroke);
            painter.line_segment([Pos2::new(c.x + m, c.y - m), Pos2::new(c.x + d, c.y - m)], stroke);

            painter.line_segment([Pos2::new(c.x - d, c.y + m), Pos2::new(c.x - m, c.y + m)], stroke);
            painter.line_segment([Pos2::new(c.x - m, c.y + m), Pos2::new(c.x - m, c.y + d)], stroke);

            painter.line_segment([Pos2::new(c.x + m, c.y + d), Pos2::new(c.x + m, c.y + m)], stroke);
            painter.line_segment([Pos2::new(c.x + m, c.y + m), Pos2::new(c.x + d, c.y + m)], stroke);
        }
        Icon::BubbleMenu => {
            // Cuadrícula compacta 2x2 de cuadrados pixel-retro
            let s = size * 0.26;
            let off = size * 0.20;
            for dy in [-off, off] {
                for dx in [-off, off] {
                    painter.rect_filled(
                        Rect::from_center_size(c + Vec2::new(dx, dy), Vec2::splat(s)),
                        box_round,
                        color,
                    );
                }
            }
        }
        Icon::ChevronDown => {
            painter.add(Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - r * 0.56, c.y - r * 0.24),
                    Pos2::new(c.x + r * 0.56, c.y - r * 0.24),
                    Pos2::new(c.x, c.y + r * 0.36),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::ChevronRight => {
            painter.add(Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - r * 0.24, c.y - r * 0.52),
                    Pos2::new(c.x + r * 0.38, c.y),
                    Pos2::new(c.x - r * 0.24, c.y + r * 0.52),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::DragGrip => {
            let dot = (size * 0.14).clamp(1.8, 3.0);
            let dx = size * 0.18;
            let dy = size * 0.28;
            for gy in [-dy, 0.0, dy] {
                for gx in [-dx, dx] {
                    if rounded {
                        painter.circle_filled(c + Vec2::new(gx, gy), dot * 0.52, color);
                    } else {
                        painter.rect_filled(
                            Rect::from_center_size(c + Vec2::new(gx, gy), Vec2::splat(dot)),
                            Rounding::ZERO,
                            color,
                        );
                    }
                }
            }
        }
        Icon::WindowFallback => {
            let wr = Rect::from_center_size(c, Vec2::new(size * 0.78, size * 0.66));
            painter.rect_stroke(wr, box_round, stroke);
            painter.rect_filled(
                Rect::from_min_max(wr.left_top(), Pos2::new(wr.right(), wr.top() + size * 0.16)),
                box_round,
                color,
            );
        }
    }
}
