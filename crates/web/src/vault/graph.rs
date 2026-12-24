//! 연결 그림 — 기능과 적용한 곳을 점과 선으로. 자리 잡기는 순수 함수라 시험할 수 있다.
use proto::vault::VaultItem;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Link {
    Applied,
    Asked,
    Similar,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Node {
    /// 기능 id 또는 곳 이름.
    pub key: String,
    /// 기능이면 목록에서의 차례.
    pub item: Option<usize>,
    pub text: String,
    pub r: f64,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    /// 묶음 자리 (번호, x, y, 폭, 높이).
    cell: (usize, f64, f64, f64, f64),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize, Link)>,
    pub w: f64,
    pub h: f64,
    /// 연결이 없는 기능의 차례.
    pub lone: Vec<usize>,
}

const STEPS: usize = 420;
/// 묶음 한 줄의 가장 작은 키 — 점 둘이 위아래로 들어간다.
const ROW_MIN: f64 = 170.0;

fn hangul(s: &str) -> bool {
    s.chars().any(|c| ('가'..='힣').contains(&c))
}

fn short(i: &VaultItem) -> String {
    let s = if i.short.is_empty() {
        &i.title
    } else {
        &i.short
    };
    if s.chars().count() <= 10 {
        return s.clone();
    }
    s.chars().take(9).chain(['…']).collect()
}

impl Graph {
    fn place(&mut self, name: &str) -> usize {
        if let Some(k) = self
            .nodes
            .iter()
            .position(|n| n.item.is_none() && n.key == name)
        {
            return k;
        }
        let em = if hangul(name) { 12.0 } else { 7.6 };
        self.nodes.push(Node {
            key: name.into(),
            item: None,
            text: name.into(),
            r: 0.0,
            w: name.chars().count() as f64 * em + 24.0,
            h: 34.0,
            x: 0.0,
            y: 0.0,
            cell: (0, 0.0, 0.0, 0.0, 0.0),
        });
        self.nodes.len() - 1
    }

    fn degree(&self, n: usize) -> usize {
        self.edges.iter().filter(|e| e.0 == n || e.1 == n).count()
    }

    pub fn touches(&self, a: usize, b: usize) -> bool {
        self.edges
            .iter()
            .any(|e| (e.0 == a && e.1 == b) || (e.0 == b && e.1 == a))
    }

    /// 이어진 것끼리 묶는다. 큰 묶음부터.
    fn groups(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.nodes.len()];
        let mut out = vec![];
        for s in 0..self.nodes.len() {
            if std::mem::replace(&mut seen[s], true) {
                continue;
            }
            let mut g = vec![s];
            let mut k = 0;
            while k < g.len() {
                for &(a, b, _) in &self.edges {
                    let y = match g[k] {
                        x if x == a => b,
                        x if x == b => a,
                        _ => continue,
                    };
                    if !std::mem::replace(&mut seen[y], true) {
                        g.push(y);
                    }
                }
                k += 1;
            }
            out.push(g);
        }
        out.sort_by_key(|g| std::cmp::Reverse(g.len()));
        out
    }
}

/// `asked` = 요청만 한 프로젝트도 그린다.
pub fn layout(items: &[VaultItem], width: f64, asked: bool) -> Graph {
    let w = width.max(280.0);
    let narrow = w < 600.0;
    let mut g = Graph {
        w,
        ..Graph::default()
    };
    let near = |i: &VaultItem| -> Vec<usize> {
        items
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                o.id != i.id
                    && (i.near.iter().any(|n| n.0 == o.id) || o.near.iter().any(|n| n.0 == i.id))
            })
            .map(|(k, _)| k)
            .collect()
    };
    let mut node_of = vec![None; items.len()];
    for (k, i) in items.iter().enumerate() {
        let linked = i.ap.is_some() || (asked && !i.ev.is_empty()) || !near(i).is_empty();
        if !linked {
            g.lone.push(k);
            continue;
        }
        let r: f64 = match &i.usage {
            Some(u) if u.n.unwrap_or(0) > 20 => 26.0,
            _ => 20.0,
        };
        let text = short(i);
        node_of[k] = Some(g.nodes.len());
        g.nodes.push(Node {
            key: i.id.clone(),
            item: Some(k),
            w: (r * 2.0).max(text.chars().count() as f64 * 12.0) + 10.0,
            h: r * 2.0 + 24.0,
            text,
            r,
            x: 0.0,
            y: 0.0,
            cell: (0, 0.0, 0.0, 0.0, 0.0),
        });
    }
    for (k, i) in items.iter().enumerate() {
        let Some(n) = node_of[k] else { continue };
        let places: &[String] = i.ap.as_ref().map_or(&[], |a| &a.places);
        for p in places {
            let to = g.place(p);
            // 사라진 것은 점선 — 지금은 거기 없다.
            let kind = if i.gone.is_empty() {
                Link::Applied
            } else {
                Link::Similar
            };
            g.edges.push((n, to, kind));
        }
        if asked {
            let mut seen: Vec<&str> = vec![];
            for (_, p) in &i.ev {
                if !places.contains(p) && !seen.contains(&p.as_str()) {
                    seen.push(p);
                    let to = g.place(p);
                    g.edges.push((n, to, Link::Asked));
                }
            }
        }
        for o in near(i).into_iter().filter(|o| *o > k) {
            if let Some(to) = node_of[o] {
                g.edges.push((n, to, Link::Similar));
            }
        }
    }
    if g.nodes.is_empty() {
        return g;
    }
    let mut k: f64 = match (asked, w) {
        (true, _) if narrow => 1.8,
        (true, _) => 2.3,
        (_, w) if w < 340.0 => 3.4,
        _ if narrow => 2.6,
        _ => 3.4,
    };
    // 자리가 모자라 겹치면 조금씩 넓혀 다시 놓는다.
    for _ in 0..8 {
        seat(&mut g, narrow, k);
        settle(&mut g, asked);
        if !crowded(&g.nodes) {
            break;
        }
        k *= 1.15;
    }
    g
}

fn crowded(nodes: &[Node]) -> bool {
    nodes.iter().enumerate().any(|(i, a)| {
        nodes[..i].iter().any(|b| {
            (a.w + b.w) / 2.0 - (a.x - b.x).abs() >= 6.0
                && (a.h + b.h) / 2.0 - (a.y - b.y).abs() >= 6.0
        })
    })
}

/// 묶음마다 크기에 맞는 자리를 따로 주고, 이음이 가장 많은 점을 가운데에 둔다.
fn seat(g: &mut Graph, narrow: bool, k: f64) {
    let groups = g.groups();
    let (mut at, mut gy) = (0, 0.0);
    while at < groups.len() {
        let per = match (narrow, at) {
            (true, _) if groups[at].len() > 3 => 1,
            (true, _) | (false, 0) => 2,
            _ => 3,
        };
        let row = &groups[at..(at + per).min(groups.len())];
        let cw = g.w / row.len() as f64;
        let ch = row.iter().fold(ROW_MIN, |h: f64, m| {
            let area: f64 = m
                .iter()
                .map(|n| (g.nodes[*n].w + 14.0) * (g.nodes[*n].h + 14.0))
                .sum();
            h.max(area * k / cw)
        });
        for (c, m) in row.iter().enumerate() {
            let gx = cw * c as f64;
            let hub = m.iter().copied().max_by_key(|n| g.degree(*n)).unwrap_or(0);
            let mut q = 0.0;
            for &n in m {
                let (mut x, mut y) = (gx + cw / 2.0, gy + ch / 2.0);
                if n != hub {
                    let a = q / (m.len() - 1) as f64 * std::f64::consts::TAU
                        - std::f64::consts::FRAC_PI_2;
                    q += 1.0;
                    x += a.cos() * cw * 0.36;
                    y += a.sin() * ch * 0.36;
                }
                let node = &mut g.nodes[n];
                (node.x, node.y, node.cell) = (x, y, (at + c, gx, gy, cw, ch));
            }
        }
        gy += ch;
        at += row.len();
    }
    g.h = gy;
}

/// 이은 것은 당기고 가까운 것은 밀어 겹치지 않게 한다.
fn settle(g: &mut Graph, free: bool) {
    let (w, h) = (g.w, g.h);
    for t in 0..STEPS {
        let c = 1.0 - t as f64 / STEPS as f64;
        for &(a, b, kind) in &g.edges {
            let (dx, dy) = (g.nodes[b].x - g.nodes[a].x, g.nodes[b].y - g.nodes[a].y);
            let l = dx.hypot(dy).max(1.0);
            let want = if kind == Link::Applied { 80.0 } else { 105.0 };
            let f = (l - want) / l * 0.05 * c;
            g.nodes[a].x += dx * f;
            g.nodes[a].y += dy * f;
            g.nodes[b].x -= dx * f;
            g.nodes[b].y -= dy * f;
        }
        for i in 1..g.nodes.len() {
            let (head, tail) = g.nodes.split_at_mut(i);
            let a = &mut tail[0];
            for b in head {
                let nz = |v: f64| -> f64 {
                    if v == 0.0 {
                        0.1
                    } else {
                        v
                    }
                };
                let (dx, dy) = (nz(a.x - b.x), nz(a.y - b.y));
                if free || a.cell.0 == b.cell.0 {
                    let f = 700.0 * c / (dx * dx + dy * dy).max(1.0);
                    a.x += dx * f;
                    a.y += dy * f;
                    b.x -= dx * f;
                    b.y -= dy * f;
                }
                let ox = (a.w + b.w) / 2.0 + 10.0 - dx.abs();
                let oy = (a.h + b.h) / 2.0 + 8.0 - dy.abs();
                if ox > 0.0 && oy > 0.0 {
                    if ox < oy {
                        a.x += dx.signum() * ox / 2.0;
                        b.x -= dx.signum() * ox / 2.0;
                    } else {
                        a.y += dy.signum() * oy / 2.0;
                        b.y -= dy.signum() * oy / 2.0;
                    }
                }
            }
        }
        for n in &mut g.nodes {
            let keep = |v: f64, lo: f64, hi: f64| v.min(hi).max(lo);
            if !free {
                let (_, x, y, cw, ch) = n.cell;
                n.x += (x + cw / 2.0 - n.x) * 0.012 * c;
                n.y += (y + ch / 2.0 - n.y) * 0.012 * c;
                n.x = keep(n.x, x + n.w / 2.0, x + cw - n.w / 2.0);
                n.y = keep(n.y, y + n.h / 2.0, y + ch - n.h / 2.0);
            }
            n.x = keep(n.x, n.w / 2.0 + 2.0, w - n.w / 2.0 - 2.0);
            n.y = keep(n.y, n.h / 2.0 + 2.0, h - n.h / 2.0 - 2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::vault::Applied;

    fn items(n: usize) -> Vec<VaultItem> {
        (0..n)
            .map(|k| VaultItem {
                id: format!("i{k}"),
                title: format!("기능 이름 {k}"),
                name: format!("n{k}"),
                ap: (k % 3 != 2).then(|| Applied {
                    day: "2026-12-01".into(),
                    places: vec![["dev:ui 스킬", "모든 프로젝트"][k % 2].into()],
                }),
                near: if k == 5 {
                    vec![("i2".into(), "비슷함".into())]
                } else {
                    vec![]
                },
                ev: vec![("2026-12-01".into(), format!("p{}", k % 4))],
                ..VaultItem::default()
            })
            .collect()
    }

    #[test]
    fn nodes_stay_inside_and_apart() {
        for (n, w) in [
            (1, 320.0),
            (12, 288.0),
            (12, 390.0),
            (12, 720.0),
            (30, 358.0),
            (30, 720.0),
        ] {
            for asked in [false, true] {
                let v = items(n);
                let g = layout(&v, w, asked);
                assert_eq!(
                    g.nodes.iter().filter(|x| x.item.is_some()).count() + g.lone.len(),
                    n
                );
                assert!(
                    g.h < 90.0 * n as f64 + 400.0,
                    "{n} {w} {asked} 너무 길다 {:.0}",
                    g.h
                );
                for (i, a) in g.nodes.iter().enumerate() {
                    assert!(
                        a.x - a.w / 2.0 >= 0.0 && a.x + a.w / 2.0 <= g.w,
                        "{n} {w} {asked} 옆으로 나감"
                    );
                    assert!(
                        a.y - a.h / 2.0 >= 0.0 && a.y + a.h / 2.0 <= g.h,
                        "{n} {w} {asked} 위아래로 나감"
                    );
                    for b in &g.nodes[..i] {
                        let (ox, oy) = (
                            (a.w + b.w) / 2.0 - (a.x - b.x).abs(),
                            (a.h + b.h) / 2.0 - (a.y - b.y).abs(),
                        );
                        assert!(
                            ox < 6.0 || oy < 6.0,
                            "{n} {w} {asked}: {} 와 {} 가 겹침 {ox:.0}x{oy:.0}",
                            a.text,
                            b.text
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn links_follow_data() {
        let mut v = items(6);
        v[0].gone = "덮임".into();
        let g = layout(&v, 720.0, false);
        let at = |k: &str| g.nodes.iter().position(|n| n.key == k).unwrap();
        assert!(g.touches(at("i5"), at("i2")), "한쪽에만 적어도 잇는다");
        assert!(
            g.edges
                .contains(&(at("i0"), at("dev:ui 스킬"), Link::Similar)),
            "사라진 것은 점선"
        );
        assert!(g
            .edges
            .contains(&(at("i1"), at("모든 프로젝트"), Link::Applied)));
        assert!(layout(&[], 720.0, true).nodes.is_empty());
    }
}
