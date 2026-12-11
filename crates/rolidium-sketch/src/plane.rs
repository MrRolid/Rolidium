// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
use glam::{DVec2, DVec3};

/// Where a sketch lives in 3D: origin, outward normal and the direction of the sketch X axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneDef {
    pub origin: DVec3,
    pub normal: DVec3,
    pub x_dir: DVec3,
}

impl PlaneDef {
    /// The world XY plane.
    pub fn base() -> Self {
        PlaneDef {
            origin: DVec3::ZERO,
            normal: DVec3::Z,
            x_dir: DVec3::X,
        }
    }

    /// The world XZ plane, seen from the front (x to the right, y of the sketch is world Z).
    pub fn xz() -> Self {
        PlaneDef {
            origin: DVec3::ZERO,
            normal: -DVec3::Y,
            x_dir: DVec3::X,
        }
    }

    /// The world YZ plane, seen from the right (x of the sketch is world Y, y is world Z).
    pub fn yz() -> Self {
        PlaneDef {
            origin: DVec3::ZERO,
            normal: DVec3::X,
            x_dir: DVec3::Y,
        }
    }

    /// Plane of a flat face, and the rule of every sketch plane (D175): however the plane was chosen, the sketch origin is the point of the plane nearest to the world
    /// origin (the world origin projected square onto it), never the clicked point. The first axis:
    /// - on a level plane the world X;
    /// - on any other plane the projection of the world X or Y, whichever lies nearer to the plane (the longer projection; X when they are alike), turned so that the second
    ///   axis points up (the world Z is never the first axis: on a wall the second axis stays the upright one, as the view shows the wall from outside).
    ///
    /// So on planes parallel to XY, XZ and YZ the axes are the main axes and the grid of the sketch lies on the grid of the document. (Up to D174 the first axis of a plane that
    /// was not level was Z x normal: the same on level, upright and once-slanted planes, only planes slanted both ways differ now.)
    pub fn from_face(point_on_plane: DVec3, outward_normal: DVec3) -> Self {
        let n = outward_normal.normalize();
        PlaneDef {
            origin: n * n.dot(point_on_plane),
            normal: n,
            x_dir: Self::first_axis(n),
        }
    }

    /// A plane through `point` square to `direction` whose side is not given by a face (a plane square to an edge, through an axis): the normal is turned toward the viewer
    /// of the default view ([`PlaneDef::facing`]), so the same plane always gets the same axes; origin and axes by the rule of [`PlaneDef::from_face`].
    pub fn through(point: DVec3, direction: DVec3) -> Self {
        Self::from_face(point, Self::facing(direction))
    }

    /// `n` or `-n`, whichever looks toward (+X, -Y, +Z), as the normals of the base planes XY, XZ (seen from the front) and YZ (seen from the right) do; on a plane square to
    /// that direction Z, then X, then -Y decide.
    pub fn facing(n: DVec3) -> DVec3 {
        let n = n.normalize();
        let s = n.dot(DVec3::new(1.0, -1.0, 1.0));
        let key = if s.abs() > 1e-9 {
            s
        } else if n.z.abs() > 1e-9 {
            n.z
        } else if n.x.abs() > 1e-9 {
            n.x
        } else {
            -n.y
        };
        if key < 0.0 {
            -n
        } else {
            n
        }
    }

    /// The first axis of a sketch on a plane with the normal `n` (see [`PlaneDef::from_face`]).
    pub fn first_axis(n: DVec3) -> DVec3 {
        let proj = |v: DVec3| v - n * v.dot(n);
        if n.z.abs() > 1.0 - 1e-9 {
            return proj(DVec3::X).normalize();
        }
        let (px, py) = (proj(DVec3::X), proj(DVec3::Y));
        let mut x = if px.length() >= py.length() - 1e-9 { px } else { py }.normalize();
        if n.cross(x).z < -1e-12 {
            x = -x;
        }
        x
    }

    /// The same plane with the origin and the axes of the rule of [`PlaneDef::from_face`] (the normal is kept).
    pub fn canonical(&self) -> Self {
        Self::from_face(self.origin, self.normal)
    }

    pub fn y_dir(&self) -> DVec3 {
        self.normal.cross(self.x_dir).normalize()
    }

    pub fn to_3d(&self, p: DVec2) -> DVec3 {
        self.origin + self.x_dir * p.x + self.y_dir() * p.y
    }

    pub fn to_2d(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.x_dir), d.dot(self.y_dir()))
    }

    /// Intersection of a ray with the plane (in sketch coordinates), if it hits in front of the origin.
    pub fn ray_hit(&self, origin: DVec3, dir: DVec3) -> Option<(DVec2, f64)> {
        let denom = dir.dot(self.normal);
        if denom.abs() < 1e-9 {
            return None;
        }
        let t = (self.origin - origin).dot(self.normal) / denom;
        if t < 0.0 {
            return None;
        }
        Some((self.to_2d(origin + dir * t), t))
    }

    pub fn same_plane(&self, other: &PlaneDef) -> bool {
        self.normal.dot(other.normal) > 1.0 - 1e-9
            && (self.origin - other.origin).dot(self.normal).abs() < 1e-6
    }
}
