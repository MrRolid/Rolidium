// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Raw `cxx` bridge to Open CASCADE. The only module in the workspace that touches OCCT.
//! Everything here is wrapped by the safe API in `lib.rs`.

#[allow(clippy::too_many_arguments)]
#[cxx::bridge(namespace = "rol")]
pub mod ffi {
    /// The triangles of a shape alone (`mesh_points`).
    struct PointMesh {
        positions: Vec<f32>,
        indices: Vec<u32>,
        tri_face: Vec<u32>,
    }
    /// Triangle mesh of a shape plus polylines of its topological edges.
    struct MeshData {
        positions: Vec<f32>,
        normals: Vec<f32>,
        indices: Vec<u32>,
        /// One face index per triangle.
        tri_face: Vec<u32>,
        /// Edge polyline points (xyz triples).
        edge_points: Vec<f32>,
        /// `edge_offsets[i]..edge_offsets[i+1]` are the points (not floats) of polyline `i`.
        edge_offsets: Vec<u32>,
        /// Edge index of each polyline.
        edge_ids: Vec<u32>,
        /// 1 for an edge whose two faces continue each other smoothly (or a seam of one face), else 0.
        edge_smooth: Vec<u8>,
        /// One byte per face: 1 when the face was triangulated with the fine deflection.
        face_fine: Vec<u8>,
    }

    struct FaceInfo {
        /// 0 plane, 1 cylinder, 2 cone, 3 sphere, 4 torus, 5 other
        kind: u32,
        /// Plane: outward unit normal. Cylinder/cone: axis. Otherwise zero.
        nx: f64,
        ny: f64,
        nz: f64,
        /// Plane/cylinder/cone/sphere/torus: a point on the axis or plane origin.
        ox: f64,
        oy: f64,
        oz: f64,
        radius: f64,
        area: f64,
        /// Number of inner wires (holes).
        inner_wires: u32,
    }

    struct EdgeInfo {
        /// 0 line, 1 circle (full or arc), 2 other
        kind: u32,
        sx: f64,
        sy: f64,
        sz: f64,
        ex: f64,
        ey: f64,
        ez: f64,
        radius: f64,
        length: f64,
    }

    struct Props {
        volume: f64,
        area: f64,
        min: [f64; 3],
        max: [f64; 3],
        centroid: [f64; 3],
    }

    struct OpResult {
        shape: SharedPtr<Shape>,
        /// Triples `(source_arg, source_face, result_face)`; `source_arg` 0 is the
        /// first operand, 1 the second.
        history: Vec<u32>,
    }

    unsafe extern "C++" {
        include!("bridge.h");

        type Shape;
        fn solid_count(shape: &Shape) -> Result<u32>;

        fn make_box(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Result<SharedPtr<Shape>>;
        fn make_cylinder(
            radius: f64,
            height: f64,
            origin: [f64; 3],
            axis: [f64; 3],
        ) -> Result<SharedPtr<Shape>>;
        fn make_cone(
            r1: f64,
            r2: f64,
            height: f64,
            origin: [f64; 3],
            axis: [f64; 3],
        ) -> Result<SharedPtr<Shape>>;
        /// `plane` = origin, normal, x direction (9 numbers). See `Profile` encoding in lib.rs.
        fn make_planar_face(plane: [f64; 9], profile: &[f64]) -> Result<SharedPtr<Shape>>;
        fn make_planar_face_for(
            plane: [f64; 9],
            profile: &[f64],
            sweep: f64,
            seam_turn: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn revolve(shape: &Shape, point: [f64; 3], dir: [f64; 3], angle: f64) -> Result<SharedPtr<Shape>>;
        fn face_frame(face: &Shape) -> Result<Vec<f64>>;
        fn face_matches_turned(
            a: &Shape,
            b: &Shape,
            point: [f64; 3],
            dir: [f64; 3],
            angle: f64,
        ) -> Result<bool>;
        /// Whether `a` moved (or mirrored) by the 3x4 matrix `m` (rows) lies on `b`.
        fn face_matches_moved(a: &Shape, b: &Shape, m: [f64; 12]) -> Result<bool>;
        /// A copy of the shape moved (or mirrored) by the 3x4 matrix `m` (rows).
        fn moved_copy(shape: &Shape, m: [f64; 12]) -> Result<SharedPtr<Shape>>;
        /// The largest value of (q . d) over the points q of a flat face.
        fn face_extent(face: &Shape, d: [f64; 3]) -> Result<f64>;
        fn loft_along(
            a: &Shape,
            b: &Shape,
            poles: &[f64],
            aux: &[f64],
            marks: &[f64],
        ) -> Result<SharedPtr<Shape>>;
        fn face_loops(face: &Shape, per_edge: usize) -> Result<Vec<f64>>;
        fn transform_shape(
            shape: &Shape,
            pivot: [f64; 3],
            axis: [f64; 3],
            angle: f64,
            t: [f64; 3],
        ) -> Result<OpResult>;
        /// A compound of the solids of `acc` (none when `first`) and the solids of `s` (used as one tool of a boolean).
        fn compound_append(acc: &Shape, s: &Shape, first: bool) -> Result<SharedPtr<Shape>>;
        fn mirror_shape(shape: &Shape, point: [f64; 3], normal: [f64; 3]) -> Result<OpResult>;
        fn scale_shape(shape: &Shape, centre: [f64; 3], f: [f64; 3]) -> Result<OpResult>;
        fn surface_problems() -> Result<Vec<u32>>;
        fn solid_from_surfaces(
            pts: &[f64],
            point_tol: &[f64],
            surf_kind: &[u32],
            surf_params: &[f64],
            edge_kind: &[u32],
            edge_v: &[u32],
            edge_params: &[f64],
            edge_tol: &[f64],
            loop_edges: &[u32],
            loop_offsets: &[u32],
            face_offsets: &[u32],
            face_surf: &[u32],
            face_area: &[f64],
            tol: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn solid_from_polygons(
            pts: &[f64],
            loop_vertices: &[u32],
            loop_offsets: &[u32],
            face_offsets: &[u32],
            point_tol: &[f64],
            fallback_vertices: &[u32],
            fallback_offsets: &[u32],
            tol: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn prism(shape: &Shape, v: [f64; 3]) -> Result<SharedPtr<Shape>>;
        fn direct_faces(shape: &Shape) -> Result<SharedPtr<Shape>>;

        fn point_in_solid(shape: &Shape, p: [f64; 3]) -> Result<bool>;
        fn point_outside(shape: &Shape, p: [f64; 3]) -> Result<bool>;
        fn max_tolerance(shape: &Shape) -> Result<f64>;
        /// R3-3: the tolerance of every edge, in the order of the edges.
        fn edge_tolerances(shape: &Shape) -> Result<Vec<f64>>;
        fn limit_tolerance(shape: &Shape, limit: f64) -> Result<SharedPtr<Shape>>;
        fn solid_at(shape: &Shape, index: u32) -> Result<SharedPtr<Shape>>;
        fn face_count(shape: &Shape) -> u32;
        fn edge_count(shape: &Shape) -> u32;
        fn face_info(shape: &Shape, index: u32) -> Result<FaceInfo>;
        fn edge_info(shape: &Shape, index: u32) -> Result<EdgeInfo>;
        /// The distance of a point from every edge (a negative number: the edge has no curve).
        fn edge_distances(shape: &Shape, point: [f64; 3]) -> Result<Vec<f64>>;
        fn face_shape(shape: &Shape, index: u32) -> Result<SharedPtr<Shape>>;
        /// Boundary of a face: points (xyz floats) and polyline start offsets (in points).
        fn face_outline(
            shape: &Shape,
            index: u32,
            deflection: f64,
            points: &mut Vec<f32>,
            offsets: &mut Vec<u32>,
        ) -> Result<()>;
        /// Indices of the edges bounding a face.
        fn face_edges(shape: &Shape, index: u32) -> Result<Vec<u32>>;

        /// `op`: 0 fuse, 1 cut (a - b), 2 common.
        fn boolean_op(a: &Shape, b: &Shape, op: u32, unify: bool) -> Result<OpResult>;
        fn unify_same_domain(shape: &Shape) -> Result<OpResult>;
        /// R3-2: the faces of the shape that nearly coincide with faces of the same kind: triples (face, group, how far it moves).
        fn near_faces(shape: &Shape, tol: f64) -> Result<Vec<f64>>;
        /// R3-2: every group of faces that nearly coincide put on one surface.
        fn unify_near_faces(shape: &Shape, tol: f64) -> Result<OpResult>;
        /// R3-3: thin parts along faces that nearly coincide: triples (face, face, the largest distance of their surfaces).
        fn thin_parts(shape: &Shape, tol: f64) -> Result<Vec<f64>>;
        fn fillet_edges(shape: &Shape, edges: &[u32], radius: f64) -> Result<OpResult>;
        fn defeature_faces(shape: &Shape, faces: &[u32]) -> Result<OpResult>;
        fn shell_solid(shape: &Shape, faces: &[u32], thickness: f64, arcs: bool) -> Result<OpResult>;
        fn blend_scan(shape: &Shape) -> Result<Vec<f64>>;
        fn blend_chain(shape: &Shape, edges: &[u32], chamfer: bool) -> Result<Vec<u32>>;
        fn fillet_edges_radii(shape: &Shape, edges: &[u32], radii: &[f64]) -> Result<OpResult>;
        fn chamfer_edges_asym(
            shape: &Shape,
            edges: &[u32],
            faces: &[u32],
            d1: &[f64],
            d2: &[f64],
        ) -> Result<OpResult>;
        fn chamfer_edges(shape: &Shape, edges: &[u32], distance: f64) -> Result<OpResult>;
        type Sewer;
        fn new_sewer(tolerance: f64) -> Result<UniquePtr<Sewer>>;
        fn sewer_add(sewer: Pin<&mut Sewer>, shape: &Shape) -> Result<()>;
        fn sewer_finish(sewer: Pin<&mut Sewer>) -> Result<SharedPtr<Shape>>;

        fn mesh_shape(shape: &Shape, linear: f64, angular: f64) -> Result<MeshData>;
        fn mesh_points(shape: &Shape, linear: f64, angular: f64, not_needed: usize) -> Result<PointMesh>;
        fn curved_faces(shape: &Shape) -> Result<Vec<u8>>;
        fn mesh_shape_private(shape: &Shape, linear: f64, angular: f64) -> Result<MeshData>;
        fn mesh_shape_regions(
            shape: &Shape,
            linear: f64,
            angular: f64,
            min_size: f64,
            fine: &[u8],
        ) -> Result<MeshData>;
        fn check_shape(shape: &Shape) -> Result<bool>;
        fn check_reason(shape: &Shape) -> Result<i32>;
        fn progress_fraction() -> f64;
        fn loft_points(pts: &[f64], per: usize, tips: [f64; 8]) -> Result<SharedPtr<Shape>>;
        fn offset_solid(shape: &Shape, distance: f64, arcs: bool) -> Result<SharedPtr<Shape>>;
        fn points_to_surface(shape: &Shape, pts: &[f64]) -> Result<Vec<f64>>;
        fn props(shape: &Shape) -> Result<Props>;
        /// Section with a plane: flat encoding, see `section` in lib.rs.
        fn section_plane(
            shape: &Shape,
            origin: [f64; 3],
            normal: [f64; 3],
            tolerance: f64,
        ) -> Result<Vec<f64>>;

        /// The moments of a slab of the body round a plane: see `Solid::section_inertia`.
        fn section_inertia(
            shape: &Shape,
            origin: [f64; 3],
            normal: [f64; 3],
            thickness: f64,
        ) -> Result<Vec<f64>>;
        fn edge_face(shape: &Shape, index: u32) -> Result<SharedPtr<Shape>>;
        fn edge_ends(shape: &Shape, index: u32) -> Result<Vec<f64>>;
        fn edge_geom(shape: &Shape, index: u32) -> Result<Vec<f64>>;
        fn has_self_intersections(shape: &Shape) -> Result<bool>;
        fn shape_distance(
            a: &Shape,
            ka: [u32; 2],
            pa: [f64; 3],
            b: &Shape,
            kb: [u32; 2],
            pb: [f64; 3],
        ) -> Result<Vec<f64>>;
        fn set_cancel(on: bool);
        /// The address of an `AtomicBool` that ends the calls of the calling thread as cancelled when it is set (0: none): the time of the other ways of a boolean (R4-2).
        fn set_time_up(flag: usize);
        fn abandon_running() -> Result<()>;
        fn job_begin();
        fn volume_of(shape: &Shape) -> Result<f64>;
        fn shape_diag(shape: &Shape) -> Result<String>;
        fn solid_distance(a: &Shape, b: &Shape) -> Result<f64>;
        fn contact_of(a: &Shape, b: &Shape, within: f64) -> Result<Vec<f64>>;
        fn pair_relation(a: &Shape, b: &Shape, want_shared: bool) -> Result<Vec<f64>>;
        fn pair_shared(a: &Shape, b: &Shape) -> Result<f64>;
        fn bounds_of(shape: &Shape) -> Result<Vec<f64>>;
        fn face_scales(shape: &Shape) -> Result<Vec<f64>>;
        fn take_stages() -> Result<String>;
        fn set_threads(n: i32) -> Result<()>;
        fn set_mesh_serial(on: bool);
        fn set_fuzzy(v: f64);
        fn set_glue(v: i32);
        fn journal_path(path: &str) -> Result<()>;
        fn journal_line(line: &str, context: bool) -> Result<()>;
        fn crash_count() -> i32;
        fn provoke_fault(kind: i32) -> Result<()>;
        /// The number of a shape in this process, never used again (R3-6b).
        fn shape_uid(shape: &Shape) -> u64;
        /// The calling thread is the one of the window: it never waits long for the lock of the native calls.
        fn set_ui_thread();
        /// The most a calculation that runs beside its call may take on the calling thread (seconds, 0: no limit).
        fn set_time_limit(seconds: f64);
        /// The job of the calling thread was given up.
        fn job_abandoned() -> bool;
        /// How many questions of the calling thread the kernel refused (it was busy for too long, or the job was given up).
        fn refused_calls() -> u64;
        /// What the calling thread set for its native calls: the fuzzy value, the glue, the number of threads, the time limit.
        fn thread_settings() -> Result<Vec<f64>>;
        fn shared_keys(shape: &Shape) -> Result<Vec<u64>>;
        fn cancel_requested() -> bool;
        fn take_thread_stats() -> Result<Vec<f64>>;
        fn take_thread_worst() -> Result<String>;
        fn make_path(data: &[f64]) -> Result<SharedPtr<Shape>>;
        fn exact_thread(d: &[f64], profile: &[f64]) -> Result<SharedPtr<Shape>>;
        fn edges_wire(shape: &Shape, edges: &[u32]) -> Result<SharedPtr<Shape>>;
        fn path_info(path: &Shape) -> Result<Vec<f64>>;
        fn path_points(path: &Shape, deflection: f64) -> Result<Vec<f64>>;
        fn sweep_face(
            face: &Shape,
            path: &Shape,
            fixed: bool,
            ax: f64,
            ay: f64,
            az: f64,
            rounded: bool,
        ) -> Result<SharedPtr<Shape>>;
        type Loft;
        fn new_loft(ruled: bool) -> Result<UniquePtr<Loft>>;
        fn loft_add(l: Pin<&mut Loft>, face: &Shape) -> Result<()>;
        fn loft_finish(l: Pin<&mut Loft>) -> Result<SharedPtr<Shape>>;
        type StepWriter;
        fn new_step_writer() -> Result<UniquePtr<StepWriter>>;
        fn step_writer_add(w: Pin<&mut StepWriter>, shape: &Shape) -> Result<()>;
        fn step_writer_add_named(w: Pin<&mut StepWriter>, shape: &Shape, name: &str) -> Result<()>;
        fn read_step_names(data: &[u8]) -> Result<Vec<String>>;
        fn step_writer_finish(w: Pin<&mut StepWriter>) -> Result<Vec<u8>>;
        fn write_step(shape: &Shape) -> Result<Vec<u8>>;
        fn read_step(data: &[u8]) -> Result<SharedPtr<Shape>>;
        fn write_brep(shape: &Shape) -> Result<Vec<u8>>;
        fn read_brep(data: &[u8]) -> Result<SharedPtr<Shape>>;
    }
}

// Shapes are immutable once built and every native call is serialised by a global lock.
unsafe impl Send for ffi::Shape {}
unsafe impl Sync for ffi::Shape {}
