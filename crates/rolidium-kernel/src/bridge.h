// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#pragma once
#include <STEPControl_Writer.hxx>
#include <array>
#include <memory>
#include <mutex>
#include <vector>
#include "rust/cxx.h"

#include <BRepBuilderAPI_Sewing.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <exception>
#include <new>

// D178: what turns an exception of the native side into an error of a Rust `Result` at the border (every function of the bridge that can
// throw is declared with a `Result` in occt.rs). The default of cxx catches only `std::exception`: an error of Open CASCADE thrown outside
// a guard, or anything else, would end the program in `std::terminate`. Here every kind is caught, so no exception ever crosses the border.
namespace rust {
namespace behavior {
template <typename Try, typename Fail>
static void trycatch(Try&& func, Fail&& fail) noexcept try {
    func();
} catch (const std::bad_alloc&) {
    fail("not enough memory for the native calculation");
} catch (const std::exception& e) {
    fail(e.what());
} catch (const Standard_Failure& e) {
    const char* m = e.GetMessageString();
    fail(m != nullptr && *m != 0 ? m : "Open CASCADE error");
} catch (...) {
    fail("unknown native error");
}
}  // namespace behavior
}  // namespace rust

namespace rol {

struct MeshData;
struct PointMesh;
struct FaceInfo;
struct EdgeInfo;
struct Props;
struct OpResult;

/// Immutable shape plus index maps of its faces and edges. Indices are the stable
/// identities the rest of the application uses.
class Shape {
public:
    explicit Shape(const TopoDS_Shape& s);
    TopoDS_Shape s;
    TopTools_IndexedMapOfShape faces;
    TopTools_IndexedMapOfShape edges;
    // the number of this shape in this process (a number is never used again): the helper process of the kernel knows the shapes it keeps by it (R3-6b)
    const uint64_t uid;
};

std::shared_ptr<Shape> make_box(double x0, double y0, double z0, double x1, double y1, double z1);
std::shared_ptr<Shape> make_cylinder(double radius, double height, std::array<double, 3> origin, std::array<double, 3> axis);
std::shared_ptr<Shape> make_cone(double r1, double r2, double height, std::array<double, 3> origin, std::array<double, 3> axis);
std::shared_ptr<Shape> make_planar_face(std::array<double, 9> plane, rust::Slice<const double> profile);
std::shared_ptr<Shape> make_planar_face_for(std::array<double, 9> plane, rust::Slice<const double> profile, double sweep, double seam_turn);
std::shared_ptr<Shape> prism(const Shape& shape, std::array<double, 3> v);
std::shared_ptr<Shape> direct_faces(const Shape& shape);

std::shared_ptr<Shape> revolve(const Shape& shape, std::array<double, 3> point, std::array<double, 3> dir, double angle);
OpResult transform_shape(const Shape& shape, std::array<double, 3> pivot, std::array<double, 3> axis, double angle, std::array<double, 3> t);
std::shared_ptr<Shape> compound_append(const Shape& acc, const Shape& s, bool first);
OpResult mirror_shape(const Shape& shape, std::array<double, 3> point, std::array<double, 3> normal);
OpResult scale_shape(const Shape& shape, std::array<double, 3> centre, std::array<double, 3> f);
rust::Vec<uint32_t> surface_problems();
std::shared_ptr<Shape> solid_from_surfaces(rust::Slice<const double> pts, rust::Slice<const double> point_tol, rust::Slice<const uint32_t> surf_kind, rust::Slice<const double> surf_params, rust::Slice<const uint32_t> edge_kind, rust::Slice<const uint32_t> edge_v, rust::Slice<const double> edge_params, rust::Slice<const double> edge_tol, rust::Slice<const uint32_t> loop_edges, rust::Slice<const uint32_t> loop_offsets, rust::Slice<const uint32_t> face_offsets, rust::Slice<const uint32_t> face_surf, rust::Slice<const double> face_area, double tol);
std::shared_ptr<Shape> solid_from_polygons(rust::Slice<const double> pts, rust::Slice<const uint32_t> loop_vertices, rust::Slice<const uint32_t> loop_offsets, rust::Slice<const uint32_t> face_offsets, rust::Slice<const double> point_tol, rust::Slice<const uint32_t> fallback_vertices, rust::Slice<const uint32_t> fallback_offsets, double tol);
uint32_t solid_count(const Shape& shape);
bool point_in_solid(const Shape& shape, std::array<double, 3> p);
bool point_outside(const Shape& sh, std::array<double, 3> p);
double max_tolerance(const Shape& sh);
std::shared_ptr<Shape> limit_tolerance(const Shape& sh, double limit);
std::shared_ptr<Shape> solid_at(const Shape& shape, uint32_t index);
uint32_t face_count(const Shape& shape) noexcept;
uint32_t edge_count(const Shape& shape) noexcept;
FaceInfo face_info(const Shape& shape, uint32_t index);
EdgeInfo edge_info(const Shape& shape, uint32_t index);
rust::Vec<double> edge_distances(const Shape& shape, std::array<double, 3> point);
std::shared_ptr<Shape> face_shape(const Shape& shape, uint32_t index);
void face_outline(const Shape& shape, uint32_t index, double deflection, rust::Vec<float>& points, rust::Vec<uint32_t>& offsets);
rust::Vec<uint32_t> face_edges(const Shape& shape, uint32_t index);

OpResult boolean_op(const Shape& a, const Shape& b, uint32_t op, bool unify);
OpResult unify_same_domain(const Shape& shape);
rust::Vec<double> near_faces(const Shape& shape, double tol);
OpResult unify_near_faces(const Shape& shape, double tol);
rust::Vec<double> thin_parts(const Shape& shape, double tol);
rust::Vec<double> edge_tolerances(const Shape& shape);
OpResult fillet_edges(const Shape& shape, rust::Slice<const uint32_t> edges, double radius);
OpResult defeature_faces(const Shape& shape, rust::Slice<const uint32_t> faces);
OpResult shell_solid(const Shape& shape, rust::Slice<const uint32_t> faces, double thickness, bool arcs);
rust::Vec<double> blend_scan(const Shape& shape);
rust::Vec<uint32_t> blend_chain(const Shape& shape, rust::Slice<const uint32_t> edges, bool chamfer);
OpResult fillet_edges_radii(const Shape& shape, rust::Slice<const uint32_t> edges, rust::Slice<const double> radii);
OpResult chamfer_edges_asym(const Shape& shape, rust::Slice<const uint32_t> edges, rust::Slice<const uint32_t> faces, rust::Slice<const double> d1, rust::Slice<const double> d2);
OpResult chamfer_edges(const Shape& shape, rust::Slice<const uint32_t> edges, double distance);
class Sewer {
public:
    explicit Sewer(double tol) : sew(tol) {}
    BRepBuilderAPI_Sewing sew;
};
std::unique_ptr<Sewer> new_sewer(double tolerance);
class Loft {
public:
    explicit Loft(bool r) : ruled(r) {}
    bool ruled;
    size_t holes = 0;
    std::vector<TopoDS_Wire> outer;
    std::vector<std::vector<TopoDS_Wire>> inner;
};
std::shared_ptr<Shape> edge_face(const Shape& shape, uint32_t index);
rust::Vec<double> edge_ends(const Shape& shape, uint32_t index);
/// Middle point of the edge, then centre and axis when it is a circle (zeros otherwise): 9 numbers.
rust::Vec<double> edge_geom(const Shape& shape, uint32_t index);
bool has_self_intersections(const Shape& shape);
rust::Vec<double> shape_distance(const Shape& a, std::array<uint32_t, 2> ka, std::array<double, 3> pa, const Shape& b, std::array<uint32_t, 2> kb, std::array<double, 3> pb);
void set_cancel(bool on) noexcept;
void set_time_up(size_t flag) noexcept;
void abandon_running();
void job_begin() noexcept;
double volume_of(const Shape& shape);
rust::String shape_diag(const Shape& shape);
double solid_distance(const Shape& a, const Shape& b);
rust::Vec<double> contact_of(const Shape& a, const Shape& b, double within);
rust::Vec<double> pair_relation(const Shape& a, const Shape& b, bool want_shared);
double pair_shared(const Shape& a, const Shape& b);
rust::Vec<double> bounds_of(const Shape& shape);
rust::Vec<double> face_scales(const Shape& shape);
rust::String take_stages();
void set_threads(int32_t n);
void set_mesh_serial(bool on) noexcept;
void set_fuzzy(double v) noexcept;
void set_glue(int32_t v) noexcept;
void journal_path(rust::Str path);
void journal_line(rust::Str line, bool context);
int32_t crash_count() noexcept;
void provoke_fault(int32_t kind);
uint64_t shape_uid(const Shape& shape) noexcept;
void set_ui_thread() noexcept;
void set_time_limit(double seconds) noexcept;
bool job_abandoned() noexcept;
uint64_t refused_calls() noexcept;
rust::Vec<double> thread_settings();
rust::Vec<uint64_t> shared_keys(const Shape& shape);
bool cancel_requested() noexcept;
rust::Vec<double> take_thread_stats();
rust::String take_thread_worst();
std::shared_ptr<Shape> make_path(rust::Slice<const double> data);
std::shared_ptr<Shape> exact_thread(rust::Slice<const double> d, rust::Slice<const double> profile);
std::shared_ptr<Shape> edges_wire(const Shape& shape, rust::Slice<const uint32_t> edges);
rust::Vec<double> path_info(const Shape& path);
rust::Vec<double> path_points(const Shape& path, double deflection);
std::shared_ptr<Shape> sweep_face(const Shape& face, const Shape& path, bool fixed, double ax, double ay, double az, bool rounded);
rust::Vec<double> face_frame(const Shape& face);
bool face_matches_turned(const Shape& a, const Shape& b, std::array<double, 3> p, std::array<double, 3> d, double angle);
bool face_matches_moved(const Shape& a, const Shape& b, std::array<double, 12> m);
std::shared_ptr<Shape> moved_copy(const Shape& shape, std::array<double, 12> m);
double face_extent(const Shape& face, std::array<double, 3> d);
std::shared_ptr<Shape> loft_along(const Shape& a, const Shape& b, rust::Slice<const double> poles, rust::Slice<const double> aux, rust::Slice<const double> marks);
rust::Vec<double> face_loops(const Shape& face, size_t per_edge);
std::unique_ptr<Loft> new_loft(bool ruled);
void loft_add(Loft& l, const Shape& face);
std::shared_ptr<Shape> loft_finish(Loft& l);
class StepWriter {
public:
    STEPControl_Writer w;
    int count = 0;
};
std::unique_ptr<StepWriter> new_step_writer();
void step_writer_add(StepWriter& w, const Shape& shape);
void step_writer_add_named(StepWriter& w, const Shape& shape, rust::Str name);
rust::Vec<rust::String> read_step_names(rust::Slice<const uint8_t> data);
rust::Vec<uint8_t> step_writer_finish(StepWriter& w);
void sewer_add(Sewer& sewer, const Shape& shape);
std::shared_ptr<Shape> sewer_finish(Sewer& sewer);

MeshData mesh_shape(const Shape& shape, double linear, double angular);
PointMesh mesh_points(const Shape& shape, double linear, double angular, size_t not_needed);
rust::Vec<uint8_t> curved_faces(const Shape& shape);
MeshData mesh_shape_private(const Shape& shape, double linear, double angular);
MeshData mesh_shape_regions(const Shape& shape, double linear, double angular, double min_size, rust::Slice<const uint8_t> fine);
bool check_shape(const Shape& shape);
int32_t check_reason(const Shape& shape);
double progress_fraction() noexcept;
std::shared_ptr<Shape> loft_points(rust::Slice<const double> pts, size_t per, std::array<double, 8> tips);
std::shared_ptr<Shape> offset_solid(const Shape& shape, double distance, bool arcs);
rust::Vec<double> points_to_surface(const Shape& shape, rust::Slice<const double> pts);
Props props(const Shape& shape);
rust::Vec<double> section_plane(const Shape& shape, std::array<double, 3> origin, std::array<double, 3> normal, double tolerance);
rust::Vec<double> section_inertia(const Shape& shape, std::array<double, 3> origin, std::array<double, 3> normal, double thickness);

rust::Vec<uint8_t> write_step(const Shape& shape);
std::shared_ptr<Shape> read_step(rust::Slice<const uint8_t> data);
rust::Vec<uint8_t> write_brep(const Shape& shape);
std::shared_ptr<Shape> read_brep(rust::Slice<const uint8_t> data);

}  // namespace rol
