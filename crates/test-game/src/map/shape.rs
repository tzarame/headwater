//! Convex bodies given by planes, just enough to build the test map from them.

pub type Point = [f64; 3];

const EPSILON: f64 = 0.01;

/// The inside of a body is where `normal · p ≤ distance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub normal: Point,
    pub distance: f64,
}

pub fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Plane {
    /// A plane through a point. The normal may have any length.
    pub fn new(normal: Point, through: Point) -> Self {
        let length = dot(normal, normal).sqrt();
        let normal = normal.map(|value| value / length);
        let distance = dot(normal, through);
        Self { normal, distance }
    }

    pub fn flipped(self) -> Self {
        Self {
            // `0.0 -` keeps zeros positive.
            normal: self.normal.map(|value| 0.0 - value),
            distance: 0.0 - self.distance,
        }
    }

    /// The same plane with a normal that looks along an axis rather than against it.
    /// Also returns whether it had to be turned around.
    pub fn canonical(self) -> (Self, bool) {
        let first = self.normal.iter().find(|value| value.abs() > 1e-9);
        if *first.expect("a normal is not zero") < 0.0 {
            (self.flipped(), true)
        } else {
            (self, false)
        }
    }

    /// Whether some points lie in front of the plane, and whether some lie behind it.
    pub fn sides(self, points: &[Point]) -> (bool, bool) {
        let offsets = || points.iter().map(|p| dot(self.normal, *p) - self.distance);
        (
            offsets().any(|offset| offset > EPSILON),
            offsets().any(|offset| offset < -EPSILON),
        )
    }
}

/// The box between two corners.
pub fn cuboid(mins: Point, maxs: Point) -> Vec<Plane> {
    let mut planes = Vec::new();
    for axis in 0..3 {
        let mut normal = [0.0; 3];
        normal[axis] = 1.0;
        planes.push(Plane::new(normal, maxs));
        normal[axis] = -1.0;
        planes.push(Plane::new(normal, mins));
    }
    planes
}

/// The side of a body that lies on one of its planes: clockwise when seen from outside, or empty.
pub fn polygon(planes: &[Plane], number: usize) -> Vec<Point> {
    const FAR: f64 = 65536.0;
    let Plane { normal, distance } = planes[number];
    let helper = if normal[2].abs() > 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = Plane::new(cross(normal, helper), [0.0; 3]).normal;
    let v = cross(normal, u);
    let corner = |a: f64, b: f64| {
        [0, 1, 2].map(|axis| normal[axis] * distance + (u[axis] * a + v[axis] * b) * FAR)
    };
    let mut points = vec![
        corner(-1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
    ];
    for (other, plane) in planes.iter().enumerate() {
        if other != number {
            points = clip(&points, *plane);
        }
    }
    // Corners of the map lie on whole units; cutting from far away leaves small errors.
    let clean = |value: f64| (value * 1024.0).round() / 1024.0;
    points.iter().map(|point| point.map(clean)).collect()
}

/// The part of a polygon behind a plane.
pub fn clip(points: &[Point], plane: Plane) -> Vec<Point> {
    let offset = |p: Point| dot(plane.normal, p) - plane.distance;
    let mut result: Vec<Point> = Vec::new();
    for (index, &a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        let (from, to) = (offset(a), offset(b));
        if from <= EPSILON {
            result.push(a);
        }
        if (from > EPSILON && to < -EPSILON) || (from < -EPSILON && to > EPSILON) {
            let share = from / (from - to);
            result.push([0, 1, 2].map(|axis| a[axis] + (b[axis] - a[axis]) * share));
        }
    }
    let is_same = |a: &Point, b: &Point| (0..3).all(|axis| (a[axis] - b[axis]).abs() < EPSILON);
    result.dedup_by(|a, b| is_same(a, b));
    while result.len() > 1 && is_same(&result[0], &result[result.len() - 1]) {
        result.pop();
    }
    if result.len() < 3 {
        result.clear();
    }
    result
}

/// All corners of a body, with repeats. Empty if the body has no volume.
pub fn corners(planes: &[Plane]) -> Vec<Point> {
    let mut points = Vec::new();
    for number in 0..planes.len() {
        points.extend(polygon(planes, number));
    }
    if points.is_empty() {
        return points;
    }
    let middle = middle(&points);
    let is_inside = |plane: &Plane| dot(plane.normal, middle) < plane.distance - EPSILON;
    if !planes.iter().all(is_inside) {
        points.clear();
    }
    points
}

pub fn middle(points: &[Point]) -> Point {
    [0, 1, 2].map(|axis| points.iter().map(|p| p[axis]).sum::<f64>() / points.len() as f64)
}

pub fn bounds(points: &[Point]) -> [Point; 2] {
    let along = |axis: usize| points.iter().map(move |p| p[axis]);
    [
        [0, 1, 2].map(|axis| along(axis).fold(f64::MAX, f64::min)),
        [0, 1, 2].map(|axis| along(axis).fold(f64::MIN, f64::max)),
    ]
}
