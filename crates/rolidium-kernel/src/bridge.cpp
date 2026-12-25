// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
// Open CASCADE bridge. Every exported function takes a global lock (OCCT meshing mutates
// shared TShapes) and converts OCCT/STL exceptions into std::runtime_error, which cxx
// turns into a Rust `Err`. No exception may cross the FFI boundary.

#include "bridge.h"
#include "rolidium-kernel/src/occt.rs.h"

#include <chrono>
#include <algorithm>
#if defined(__linux__)
#include <csetjmp>
#include <csignal>
#include <cstdio>
#include <unistd.h>
#endif
#include <cmath>
#include <cstdlib>
#include <ctime>
#include <mutex>
#include <memory>
#include <thread>
#include <condition_variable>
#include <sstream>
#include <string>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_GlueEnum.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <atomic>
#include <chrono>
#include <string>
#include <vector>
#include <BRepAdaptor_CompCurve.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <Law_S.hxx>
#include <Extrema_ExtPC.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BRepTools.hxx>
#include <BRepLProp_SLProps.hxx>
#include <GCPnts_QuasiUniformDeflection.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TColStd_HArray1OfReal.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <ShapeUpgrade_ShapeConvertToBezier.hxx>
#include <TColgp_HArray1OfPnt.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <Geom2d_Curve.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <ShapeFix_Face.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <ShapeCustom.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Bnd_Box.hxx>
#include <unordered_map>
#include <ShapeFix_Solid.hxx>
#include <ShapeFix_Shell.hxx>
#include <TopoDS_Shell.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Mat.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Plane.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <ElCLib.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <cstdio>
#include <functional>
#include <map>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BOPAlgo_Options.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TColStd_Array1OfInteger.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffset_Mode.hxx>
#include <GeomAbs_JoinType.hxx>
#include <TopoDS_Wire.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <gp_Ax1.hxx>
#include <gp_Vec.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Bnd_Box.hxx>
#include <BinTools.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Circle.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Poly_Triangulation.hxx>
#include <STEPControl_Reader.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TransferBRep.hxx>
#include <TransferBRep_ShapeMapper.hxx>
#include <Transfer_FinderProcess.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_TransferWriter.hxx>
#include <XSControl_WorkSession.hxx>
#include <STEPControl_Writer.hxx>
#include <ShapeFix_Solid.hxx>
#include <ShapeFix_Face.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_Printer.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <OSD_ThreadPool.hxx>
#include <atomic>
#include <TopExp_Explorer.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

namespace rol {

namespace {

// The lock of the native calls. It is reached through a pointer: a calculation that the window gave up (a cancel that the kernel did not obey within a moment, D177)
// keeps the lock it took while its call runs on, and the calls after it take a new one (see `abandon_running`).
std::atomic<std::recursive_timed_mutex*> g_lock_ptr{new std::recursive_timed_mutex()};

// The thread of the window (R3-6b). It never waits for the lock of the native calls longer than UI_WAIT_MS: a calculation that never returned kept the lock, the window asked
// the kernel about the face under the pointer, waited for ever and could be neither cancelled nor closed. After that time its question is refused (an error, or the plain value of
// a function without errors), and so are the next ones, at once, until the lock is free or was replaced (`abandon_running`). The lock is never taken from the call that holds it.
thread_local bool t_ui_thread = false;
thread_local std::recursive_timed_mutex* t_ui_refused_by = nullptr;
// How many questions of this thread were refused or given up; an answer worked out meanwhile is not kept (`refused_calls`).
thread_local uint64_t t_refused = 0;
constexpr int UI_WAIT_MS = 800;
void journal_append(const std::string& line);

// Waits for the lock that is current; a waiter whose lock was replaced meanwhile (`abandon_running`) goes on with the new one.
std::recursive_timed_mutex* lock_current() {
    const auto t0 = std::chrono::steady_clock::now();
    for (;;) {
        std::recursive_timed_mutex* m = g_lock_ptr.load();
        const bool known = t_ui_thread && t_ui_refused_by == m;
        if (known ? m->try_lock() : m->try_lock_for(std::chrono::milliseconds(50))) {
            t_ui_refused_by = nullptr;
            return m;
        }
        if (known || (t_ui_thread && std::chrono::steady_clock::now() - t0 > std::chrono::milliseconds(UI_WAIT_MS))) {
            if (!known) journal_append("kernel: the window waited too long for a calculation that holds the lock of the kernel; its questions are refused until that ends");
            t_ui_refused_by = m;
            t_refused++;
            throw std::runtime_error("the kernel is busy with a calculation");
        }
    }
}

// The generation of the jobs (D177): a thread that started its job (`job_begin`) in an older generation was given up; its next native call fails at once as cancelled.
std::atomic<uint64_t> g_epoch{1};
thread_local uint64_t t_epoch = 0;
bool thread_abandoned() { return t_epoch != 0 && t_epoch != g_epoch.load(); }

// Takes the lock of the native calls that is current now (and keeps that one until it goes out of scope).
struct KernelLock {
    std::recursive_timed_mutex* m;
    KernelLock() : m(lock_current()) {}
    ~KernelLock() { m->unlock(); }
    KernelLock(const KernelLock&) = delete;
    KernelLock& operator=(const KernelLock&) = delete;
};

// Set when an algorithm of the running (locked) call saw the cancel flag. The flag itself can be cleared by the next job before the call
// looks at it; an algorithm that stopped half way would then pass for a finished one (a damaged mesh or solid). This one stays set until
// the next locked call starts.
std::atomic<bool> g_hit{false};

// The time of the other ways of a boolean is up (R4-2): a flag of the thread that tries them (it belongs to the Rust side; null: none). It ended them by the flag of the cancel
// before, which the whole process shares, so a mesh for the view that was made meanwhile was refused as cancelled too. The locked call that runs now shows the flag of its thread to
// the threads of the kernel that work for it (`g_call_time_up`).
thread_local const std::atomic<bool>* t_time_up = nullptr;
std::atomic<const std::atomic<bool>*> g_call_time_up{nullptr};
bool time_up() { return t_time_up != nullptr && t_time_up->load(); }

[[noreturn]] void fail(const std::string& what) { throw std::runtime_error(what); }

// What the calling thread spent in native calls since it last asked (the profile of the frame: how many calls, the time waiting for the
// lock, the time running, the dearest call).
struct ThreadStats {
    double calls = 0, wait_ms = 0, run_ms = 0, worst_ms = 0;
    std::string worst;
    // by the name of the call: how many times and how long in all (the three dearest are told with the dearest call)
    std::map<std::string, std::pair<int, double>> by_name;
};
thread_local ThreadStats t_stats;

struct RunTimer {
    std::chrono::steady_clock::time_point t0 = std::chrono::steady_clock::now();
    const char* name;
    explicit RunTimer(const char* n) : name(n) {}
    ~RunTimer() {
        double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
        t_stats.calls += 1;
        t_stats.run_ms += ms;
        auto& e = t_stats.by_name[name];
        e.first += 1;
        e.second += ms;
        if (ms > t_stats.worst_ms) {
            t_stats.worst_ms = ms;
            t_stats.worst = name;
        }
    }
};

// ---- a crash inside Open CASCADE ends only the call (Linux) ----
// A fault signal (a bad pointer, a division by zero, an abort of the C++ library) inside a guarded call jumps back to the guard of that call, which turns it into an
// ordinary error; the program goes on. The handler runs on an alternative stack of its own (a deep recursion that overflows the stack is caught too). A thread that is
// not inside a guarded call (a thread of Open CASCADE's own pool, the window) gets what was there before. After a crash the memory of the kernel may be damaged, so
// the count of the crashes is kept and the program tells the person to save and restart.
std::atomic<int> g_crashes{0};
std::string g_journal_path;
std::mutex g_journal_mutex;

void journal_append(const std::string& line) {
    if (g_journal_path.empty()) return;
    std::lock_guard<std::mutex> lk(g_journal_mutex);
    FILE* f = std::fopen(g_journal_path.c_str(), "a");
    if (!f) return;
    std::fprintf(f, "[%lld] %s\n", (long long)std::time(nullptr), line.c_str());
    std::fclose(f);
}

// What the thread is doing, for the line that tells where it crashed (the Rust side puts the parameters here before a heavy operation).
thread_local char t_context[400] = {0};

#if defined(__linux__)
thread_local sigjmp_buf* t_jump = nullptr;
thread_local volatile int t_signal = 0;
thread_local bool t_altstack = false;
struct sigaction g_old_actions[4];
const int g_signals[4] = {SIGSEGV, SIGBUS, SIGFPE, SIGILL};
struct sigaction g_old_abort;

void crash_handler(int sig, siginfo_t* info, void* ctx) {
    if (t_jump) {
        t_signal = sig;
        siglongjmp(*t_jump, 1);
    }
    // not ours: what was installed before (the stack-overflow report of the Rust runtime, or the default that ends the program)
    const struct sigaction* old = nullptr;
    if (sig == SIGABRT) old = &g_old_abort;
    else for (int i = 0; i < 4; i++) if (g_signals[i] == sig) old = &g_old_actions[i];
    if (old && (old->sa_flags & SA_SIGINFO) && old->sa_sigaction) {
        old->sa_sigaction(sig, info, ctx);
    } else if (old && old->sa_handler && old->sa_handler != SIG_DFL && old->sa_handler != SIG_IGN) {
        old->sa_handler(sig);
    } else {
        signal(sig, SIG_DFL);
        raise(sig);
    }
}

void install_crash_guard() {
    static bool done = [] {
        for (int i = 0; i < 4; i++) {
            struct sigaction sa;
            sa.sa_sigaction = crash_handler;
            sigemptyset(&sa.sa_mask);
            sa.sa_flags = SA_SIGINFO | SA_ONSTACK | SA_NODEFER;
            sigaction(g_signals[i], &sa, &g_old_actions[i]);
        }
        struct sigaction sa;
        sa.sa_sigaction = crash_handler;
        sigemptyset(&sa.sa_mask);
        sa.sa_flags = SA_SIGINFO | SA_ONSTACK | SA_NODEFER;
        sigaction(SIGABRT, &sa, &g_old_abort);
        return true;
    }();
    (void)done;
    if (!t_altstack) {
        t_altstack = true;
        stack_t st;
        st.ss_size = 1 << 17;
        st.ss_sp = std::malloc(st.ss_size);
        st.ss_flags = 0;
        if (st.ss_sp) sigaltstack(&st, nullptr);
    }
}

const char* signal_name(int s) {
    switch (s) {
        case SIGSEGV: return "SIGSEGV (a bad memory access or a stack overflow)";
        case SIGBUS: return "SIGBUS (a bad memory access)";
        case SIGFPE: return "SIGFPE (an arithmetic fault)";
        case SIGILL: return "SIGILL (an illegal instruction)";
        case SIGABRT: return "SIGABRT (the library aborted)";
        default: return "a fault signal";
    }
}
#endif

template <typename F>
auto protect_call(const char* name, F&& f) -> decltype(f()) {
#if defined(__linux__)
    install_crash_guard();
    sigjmp_buf jb;
    sigjmp_buf* previous = t_jump;
    if (sigsetjmp(jb, 1) != 0) {
        int sig = t_signal;
        t_jump = previous;
        g_crashes.fetch_add(1);
        std::string what = std::string(name) + ": the kernel crashed with " + signal_name(sig);
        journal_append("KERNEL CRASH caught in " + std::string(name) + ": " + signal_name(sig) + " | " + t_context);
        throw std::runtime_error(what);
    }
    struct Restore {
        sigjmp_buf* prev;
        ~Restore() { t_jump = prev; }
    } restore{previous};
    t_jump = &jb;
    return f();
#else
    (void)name;
    return f();
#endif
}

static double now_s() {
    static const auto t0 = std::chrono::steady_clock::now();
    return std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
}

template <bool Lock, typename F>
auto guarded_impl(const char* name, F&& f) -> decltype(f()) {
    if (thread_abandoned()) {
        t_refused++;
        throw std::runtime_error(std::string(name) + ": cancelled");
    }
    std::unique_lock<std::recursive_timed_mutex> lock;
    if (Lock) {
        auto w0 = std::chrono::steady_clock::now();
        lock = std::unique_lock<std::recursive_timed_mutex>(*lock_current(), std::adopt_lock);
        t_stats.wait_ms += std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - w0).count();
        g_hit.store(false);
    }
    struct CallTimeUp {
        const std::recursive_timed_mutex* m;
        const std::atomic<bool>* previous = nullptr;
        explicit CallTimeUp(const std::recursive_timed_mutex* m) : m(m) {
            if (m) previous = g_call_time_up.exchange(t_time_up);
        }
        // (a call whose job was given up ends when another one runs with a lock of its own: that one keeps its flag)
        ~CallTimeUp() {
            if (m && m == g_lock_ptr.load()) g_call_time_up.store(previous);
        }
    } call_time_up(Lock ? lock.mutex() : nullptr);
    RunTimer run_timer(name);
    // ROLIDIUM_TRACE_NATIVE=1: every native call tells its name and its time on the standard error (to find which call does not look at the cancel flag)
    static const bool trace = std::getenv("ROLIDIUM_TRACE_NATIVE") != nullptr;
    struct Tracer {
        const char* n;
        bool on;
        std::chrono::steady_clock::time_point t0 = std::chrono::steady_clock::now();
        ~Tracer() {
            if (on) {
                double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
                if (ms > 200) std::fprintf(stderr, "native %s %.0f ms (ended at %.2f s)\n", n, ms, now_s());
            }
        }
    } tracer{name, trace};
    if (trace) std::fprintf(stderr, "native >> %s (at %.2f s)\n", name, now_s());
    static const bool quiet = [] {
        // Open CASCADE prints diagnostics to stdout; we report errors through Results instead.
        Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_Printer));
        return true;
    }();
    (void)quiet;
    try {
        return protect_call(name, f);
    } catch (const Standard_Failure& e) {
        const char* m = e.GetMessageString();
        fail(std::string(name) + ": Open CASCADE error: " + (m && *m ? m : "unspecified failure"));
    } catch (const std::exception& e) {
        fail(std::string(name) + ": " + e.what());
    } catch (...) {
        fail(std::string(name) + ": unknown native error");
    }
}

// Every native call runs one at a time, except the ones that only read their own shape (or write only what belongs to it) and are
// made to run for many bodies at once: those use `guarded_free`. The caller never works on two shapes that share data at the same moment.
template <typename F>
auto guarded(const char* name, F&& f) -> decltype(f()) {
    return guarded_impl<true>(name, std::forward<F>(f));
}
template <typename F>
auto guarded_free(const char* name, F&& f) -> decltype(f()) {
    return guarded_impl<false>(name, std::forward<F>(f));
}


// ---- cancelling a long operation ----
// A flag that the application sets from another thread; the long Open CASCADE algorithms (booleans, rounds, lofts, sweeps,
// meshing, STEP export) poll it through a progress indicator and stop with a "cancelled" error.
static std::atomic<bool> g_cancel{false};

// ---- timing of the stages of an operation (for the `times` table of the command line tool) ----
static thread_local std::vector<std::pair<std::string, double>> g_stages;

// Number of threads Open CASCADE may use inside one operation (0: its default, one per core). 1 turns the parallel modes off.
static std::atomic<int> g_threads{0};
static bool run_parallel() { return g_threads.load() != 1; }
// The mesher runs on one thread for the calling thread while this is set (a mesh that came out with holes is made again so: the parallel mesher of the kernel can leave a hole between faces on some machines).
static thread_local bool t_mesh_serial = false;
// The pool of threads of Open CASCADE serves one parallel run at a time (D171). A parallel run takes the threads of the pool that are free when it starts and keeps to
// them: the fine mesh that measures the volume of a freeform body, started while a mesh for the window had the pool, ran on one thread to its end, about ten times as
// long (the sweep along a helix of 40 turns of the selftest took 170 s instead of 28 in two runs of five; what had the pool there was the measurement of a heavy sweep
// that an earlier step cancelled, see `t_abandoned`). A check, a boolean operation, an offset and the mesh of a
// measurement wait for the pool; a mesh for the view waits a moment and otherwise runs on its own thread. Whoever holds the pool waits for nobody, so the waits end.
static std::atomic<std::recursive_timed_mutex*> g_pool_ptr{new std::recursive_timed_mutex()};
// who holds the pool (for ROLIDIUM_TRACE_NATIVE: a long wait names it)
static std::atomic<const char*> g_pool_holder{""};
static bool pool_trace() {
    static const bool on = std::getenv("ROLIDIUM_TRACE_NATIVE") != nullptr;
    return on;
}
static void pool_waited(const char* who, std::chrono::steady_clock::time_point t0, bool got) {
    double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
    if (pool_trace() && ms > 200)
        std::fprintf(stderr, "pool: %s waited %.0f ms for the pool (%s), held by %s\n", who, ms, got ? "got it" : "gave up", g_pool_holder.load());
}
struct PoolUse {
    std::unique_lock<std::recursive_timed_mutex> lock;
    PoolUse(const char* who = __builtin_FUNCTION()) : lock(*g_pool_ptr.load(), std::defer_lock) {
        auto t0 = std::chrono::steady_clock::now();
        lock.lock();
        pool_waited(who, t0, true);
        g_pool_holder.store(who);
    }
};
// The pool for a mesh: true when it may run in parallel (the pool was free within `wait_ms`); the lock is kept by `held` while the mesh runs.
static bool pool_for_mesh(std::unique_lock<std::recursive_timed_mutex>& held, int wait_ms, const char* who) {
    held = std::unique_lock<std::recursive_timed_mutex>(*g_pool_ptr.load(), std::defer_lock);
    auto t0 = std::chrono::steady_clock::now();
    const bool got = held.try_lock_for(std::chrono::milliseconds(wait_ms));
    pool_waited(who, t0, got);
    if (got) g_pool_holder.store(who);
    return got;
}
// A fuzzy value (mm) for the boolean operations of the calling thread: faces that lie on each other within it are taken as one (0: none). The other way of a boolean operation that failed because faces coincide.
static thread_local double t_fuzzy = 0.0;
// How the boolean operations of the calling thread treat faces that coincide: 0 off, 1 shift (the faces of the arguments lie on each other, the arguments only touch or are shifted), 2 full (every coinciding face is the same face).
static thread_local int t_glue = 0;

struct StageTimer {
    const char* name;
    std::chrono::steady_clock::time_point t0 = std::chrono::steady_clock::now();
    explicit StageTimer(const char* n) : name(n) {}
    ~StageTimer() {
        double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
        g_stages.emplace_back(name, ms);
    }
};


// Only for the tests (`provoke_fault`): the number of the look at the cancel flag that finds a cancel, counted from now (0: none).
static std::atomic<int64_t> g_cancel_at_look{0};

class CancelIndicator : public Message_ProgressIndicator {
public:
    // `hit` is the memory of this indicator (a mesh run has its own), `g_hit` that of the locked call
    std::atomic<bool> hit{false};
    // an indicator of a calculation that was given up (D177) says "stop" for ever; it does not mark the cancel of the calls after it
    std::atomic<bool> stopped{false};
    // an indicator of one run only: a cancel it saw once holds to its end, also when the next job cleared the flag meanwhile (the other faces of a mesh ran on for seconds, R3-7)
    bool one_run = false;
    // the time of the other ways (R4-2) as the thread that made this indicator sees it; the shared indicator looks at the call that runs
    const std::atomic<bool>* time_up_here = nullptr;
    bool UserBreak() override {
        if (one_run && hit.load()) return true;
        if (stopped.load()) {
            hit.store(true);
            return true;
        }
        const std::atomic<bool>* late = one_run ? time_up_here : g_call_time_up.load();
        if (late != nullptr && late->load()) {
            // no `g_hit`: that one stops the calls of other threads as well
            hit.store(true);
            return true;
        }
        bool b = g_cancel.load();
        // for the tests: a cancel that only this one look at the flag sees (it was cleared at once)
        if (g_cancel_at_look.load() > 0 && g_cancel_at_look.fetch_sub(1) == 1) b = true;
        if (b) { hit.store(true); g_hit.store(true); }
        return b;
    }
    void Show(const Message_ProgressScope&, const bool) override {}
};

static Handle(CancelIndicator) g_indicator = new CancelIndicator();
static std::mutex g_indicator_mx;
static Handle(CancelIndicator) current_indicator() {
    std::lock_guard<std::mutex> l(g_indicator_mx);
    return g_indicator;
}

static Message_ProgressRange progress() { return current_indicator()->Start(); }

// How far the operation that reports to the indicator is, 0 to 1 (0 when it does not report).
static double progress_fraction_now() {
    try {
        double p = current_indicator()->GetPosition();
        return (p >= 0.0 && p <= 1.0) ? p : 0.0;
    } catch (...) {
        return 0.0;
    }
}

static void check_cancelled() {
    if (g_cancel.load() || g_hit.load() || time_up() || thread_abandoned()) fail("cancelled");
}

// The thread of a calculation of `run_cancellable` (below): set when the caller stopped waiting for it (a cancel). The fine mesh of a measurement in it looks at it
// and stops, so that a measurement nobody waits for does not run on for minutes holding the pool of threads (D171: the measurement of the heavy sweep that the selftest
// cancels ran on for 100 s and the measurement of the next sweep got no threads).
static thread_local const std::atomic<bool>* t_abandoned = nullptr;
class AbandonIndicator : public Message_ProgressIndicator {
public:
    const std::atomic<bool>* flag = nullptr;
    bool UserBreak() override { return flag != nullptr && flag->load(); }
    void Show(const Message_ProgressScope&, const bool) override {}
};
// thrown past the handlers of Open CASCADE errors (a measurement that catches those must not go on with the exact integral)
struct Abandoned : std::runtime_error {
    Abandoned() : std::runtime_error("cancelled") {}
};
static void check_abandoned() {
    if (t_abandoned != nullptr && t_abandoned->load()) throw Abandoned();
}

// A calculation of Open CASCADE that cannot be stopped (the integral of the volume of a body of thousands of faces takes seconds and has no progress indicator) runs on a
// thread of its own while this call waits for it and looks at the cancel flag: a cancelled call returns at once and the thread finishes by itself, its answer is thrown
// away. Only for calculations that read the shape and write nothing that is shared.
// The most a calculation of `run_cancellable` may take on the calling thread, in seconds (0: no limit): a way that is only tried (R3-6b).
static thread_local double t_limit_s = 0.0;
// A flag of the caller that ends the wait like a cancel (the answer is not needed any more, R4-1); null: none.
static thread_local const std::atomic<bool>* t_not_needed = nullptr;

template <typename R, typename F>
R run_cancellable(const char* name, F f) {
    struct St {
        std::mutex m;
        std::condition_variable cv;
        bool done = false;
        bool failed = false;
        std::string err;
        R val{};
        std::atomic<bool> abandoned{false};
    };
    auto st = std::make_shared<St>();
    std::thread([st, f, name]() mutable {
        R v{};
        bool failed = false;
        std::string err;
        t_abandoned = &st->abandoned;
        try {
            v = guarded_free(name, [&] { return f(); });
        } catch (const std::exception& e) {
            failed = true;
            err = e.what();
        } catch (...) {
            failed = true;
            err = "unknown native error";
        }
        std::lock_guard<std::mutex> lk(st->m);
        st->val = v;
        st->failed = failed;
        st->err = err;
        st->done = true;
        st->cv.notify_all();
    }).detach();
    const auto t0 = std::chrono::steady_clock::now();
    std::unique_lock<std::mutex> lk(st->m);
    while (!st->cv.wait_for(lk, std::chrono::milliseconds(15), [&] { return st->done; })) {
        if (t_limit_s > 0.0 && std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count() > t_limit_s) {
            st->abandoned.store(true);
            fail("stopped after the time limit of this step");
        }
        if (g_cancel.load() || time_up() || thread_abandoned() || (t_not_needed != nullptr && t_not_needed->load())) {
            st->abandoned.store(true);
            fail("cancelled");
        }
    }
    if (st->failed) fail(st->err);
    return st->val;
}


/// A copy of a shape for a boolean operation. The operation makes the tolerances of the edges and vertices of its arguments as large as the intersection
/// needs, in the shapes themselves, and the bodies of the document share them: a cut that failed on a body with a thread left that body with a vertex 18 mm
/// "wide" and invalid, and every later cut of it failed (R3-3). The operations on the bodies of the document work on copies, each shape copied by itself as
/// the merges with a fuzzy value did before (D174). Tried and left: the non-destructive mode of the algorithm changed the results (a spring merged with the
/// cylinder it winds on was lost), and two shapes copied together, so that what they share stays shared, made the merge of the two halves of a shell of
/// both sides invalid.
static TopoDS_Shape copied(const TopoDS_Shape& a) {
    BRepBuilderAPI_Copy cp(a, Standard_True, Standard_False);
    return cp.Shape();
}

static std::pair<TopoDS_Shape, TopoDS_Shape> copied_pair(const TopoDS_Shape& a, const TopoDS_Shape& b) {
    return {copied(a), copied(b)};
}

/// a minus b, cancellable.
static TopoDS_Shape cut_cancellable(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
    BRepAlgoAPI_Cut cut;
    TopTools_ListOfShape args, tools;
    args.Append(a);
    tools.Append(b);
    cut.SetArguments(args);
    cut.SetTools(tools);
    cut.SetRunParallel(run_parallel());
    PoolUse pool;
    {
        StageTimer st("boolean cut");
        cut.Build(progress());
    }
    check_cancelled();
    if (!cut.IsDone() || cut.HasErrors()) fail(what);
    return cut.Shape();
}

std::shared_ptr<Shape> wrap(const TopoDS_Shape& s) {
    if (s.IsNull()) fail("operation produced a null shape");
    return std::make_shared<Shape>(s);
}

const TopoDS_Face& face_at(const Shape& sh, uint32_t i) {
    if (i >= (uint32_t)sh.faces.Extent()) fail("face index out of range");
    return TopoDS::Face(sh.faces.FindKey((int)i + 1));
}
const TopoDS_Edge& edge_at(const Shape& sh, uint32_t i) {
    if (i >= (uint32_t)sh.edges.Extent()) fail("edge index out of range");
    return TopoDS::Edge(sh.edges.FindKey((int)i + 1));
}

/// Picks the first solid out of a result, or the shape itself.
TopoDS_Shape first_solid(const TopoDS_Shape& s) {
    if (s.ShapeType() == TopAbs_SOLID) return s;
    TopExp_Explorer ex(s, TopAbs_SOLID);
    if (!ex.More()) return s;
    TopoDS_Shape first = ex.Current();
    ex.Next();
    if (ex.More()) {
        // Several solids: keep the compound, the caller decides what to do.
        return s;
    }
    return first;
}

/// Collects (arg, src_face, new_face) triples from an OCCT history.
void collect_history(const Handle(BRepTools_History)& hist, const Shape& src, uint32_t arg,
                     const Shape& result, rust::Vec<uint32_t>& out) {
    for (int i = 1; i <= src.faces.Extent(); ++i) {
        const TopoDS_Shape& f = src.faces.FindKey(i);
        bool any = false;
        auto add = [&](const TopTools_ListOfShape& l) {
            for (const TopoDS_Shape& g : l) {
                int idx = result.faces.FindIndex(g);
                if (idx > 0) {
                    out.push_back(arg);
                    out.push_back((uint32_t)(i - 1));
                    out.push_back((uint32_t)(idx - 1));
                    any = true;
                }
            }
        };
        if (!hist.IsNull()) {
            if (hist->IsRemoved(f)) continue;
            add(hist->Modified(f));
            add(hist->Generated(f));
        }
        if (!any) {
            int idx = result.faces.FindIndex(f);
            if (idx > 0) {
                out.push_back(arg);
                out.push_back((uint32_t)(i - 1));
                out.push_back((uint32_t)(idx - 1));
            }
        }
    }
}

OpResult make_result(const TopoDS_Shape& s, const Handle(BRepTools_History)& hist, const Shape* a, const Shape* b) {
    OpResult r;
    r.shape = wrap(s);
    if (a) collect_history(hist, *a, 0, *r.shape, r.history);
    if (b) collect_history(hist, *b, 1, *r.shape, r.history);
    return r;
}

}  // namespace

static std::atomic<uint64_t> g_next_uid{1};

Shape::Shape(const TopoDS_Shape& sh) : s(sh), uid(g_next_uid.fetch_add(1)) {
    TopExp::MapShapes(s, TopAbs_FACE, faces);
    TopExp::MapShapes(s, TopAbs_EDGE, edges);
}

std::shared_ptr<Shape> make_box(double x0, double y0, double z0, double x1, double y1, double z1) {
    return guarded("make_box", [&] {
        if (!(x1 > x0 && y1 > y0 && z1 > z0)) fail("box must have positive size");
        BRepPrimAPI_MakeBox mk(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1));
        mk.Build();
        if (!mk.IsDone()) fail("box construction failed");
        return wrap(mk.Shape());
    });
}

std::shared_ptr<Shape> make_cylinder(double radius, double height, std::array<double, 3> o, std::array<double, 3> a) {
    return guarded("make_cylinder", [&] {
        if (!(radius > 0 && height > 0)) fail("cylinder must have positive size");
        gp_Dir dir(a[0], a[1], a[2]);
        BRepPrimAPI_MakeCylinder mk(gp_Ax2(gp_Pnt(o[0], o[1], o[2]), dir), radius, height);
        mk.Build();
        if (!mk.IsDone()) fail("cylinder construction failed");
        return wrap(mk.Shape());
    });
}

std::shared_ptr<Shape> make_cone(double r1, double r2, double height, std::array<double, 3> o, std::array<double, 3> a) {
    return guarded("make_cone", [&] {
        if (!(r1 >= 0 && r2 >= 0 && r1 + r2 > 0 && height > 0)) fail("cone must have positive size");
        gp_Dir dir(a[0], a[1], a[2]);
        BRepPrimAPI_MakeCone mk(gp_Ax2(gp_Pnt(o[0], o[1], o[2]), dir), r1, r2, height);
        mk.Build();
        if (!mk.IsDone()) fail("cone construction failed");
        return wrap(mk.Shape());
    });
}

std::shared_ptr<Shape> make_planar_face(std::array<double, 9> pl, rust::Slice<const double> prof) {
    return make_planar_face_for(pl, prof, 0.0, 0.0);
}

/// [`make_planar_face`] for a prism along `sweep` times the normal (R3-6): with `sweep` not zero, every circle and arc of the profile is made on a circle whose
/// axis points against the sweep, so the sides of the prism are cylinders of a right-handed frame, as the cylinders of the kernel and of a moved body are. A
/// side of a left-handed frame (the circle along the sweep) lying on the round wall of a body made the merge come out turned inside out: a ring on the end of a
/// tube turned about two axes, or turned 45 degrees about Y, and with the operands the other way round even on a tube that was not turned.
std::shared_ptr<Shape> make_planar_face_for(std::array<double, 9> pl, rust::Slice<const double> prof, double sweep, double seam_turn) {
    return guarded("make_planar_face", [&] {
        gp_Pnt o(pl[0], pl[1], pl[2]);
        gp_Dir n(pl[3], pl[4], pl[5]);
        const gp_Dir axis_of_circles = sweep > 0.0 ? n.Reversed() : n;
        gp_Dir xd(pl[6], pl[7], pl[8]);
        gp_Ax3 ax(o, n, xd);
        gp_Dir yd = ax.YDirection();
        auto P = [&](double u, double v) {
            return gp_Pnt(o.X() + u * xd.X() + v * yd.X(), o.Y() + u * xd.Y() + v * yd.Y(),
                          o.Z() + u * xd.Z() + v * yd.Z());
        };
        std::vector<TopoDS_Wire> wires;
        size_t i = 0;
        const size_t n_all = prof.size();
        while (i < n_all) {
            // Loop header: marker 0, then segment count.
            if (prof[i] != 0.0 || i + 1 >= n_all) fail("malformed profile");
            size_t count = (size_t)prof[i + 1];
            i += 2;
            BRepBuilderAPI_MakeWire mw;
            // The sketch takes two ends for one point when they are within 0.00001 mm (the ends of the arcs of a spline are worked out from a centre, a radius and an angle, each with its
            // own rounding), the wire of the kernel only within 0.0000001 mm: a piece that starts within JOIN of the end of the piece before starts exactly there, and the last piece
            // ends exactly where the first one starts. (Without this an outline of a spline with dense points failed now and then with "profile segments do not connect", and the same
            // points moved by a few hundredths worked.)
            const double JOIN = 2e-5;
            gp_Pnt prev_end, first_start;
            bool have_prev = false;
            for (size_t s = 0; s < count; ++s) {
                if (i >= n_all) fail("malformed profile");
                int kind = (int)prof[i];
                const bool last = s + 1 == count;
                // the start and the end of a piece, joined to its neighbours
                auto joined = [&](gp_Pnt& a, gp_Pnt& b) {
                    if (have_prev && a.Distance(prev_end) <= JOIN) a = prev_end;
                    if (last && have_prev && b.Distance(first_start) <= JOIN) b = first_start;
                };
                TopoDS_Edge e;
                gp_Pnt given_start;
                if (kind == 1) {
                    if (i + 5 > n_all) fail("malformed profile");
                    gp_Pnt a = P(prof[i + 1], prof[i + 2]), b = P(prof[i + 3], prof[i + 4]);
                    given_start = a;
                    joined(a, b);
                    if (a.Distance(b) < 1e-9) fail("zero-length line in profile");
                    e = BRepBuilderAPI_MakeEdge(a, b);
                    i += 5;
                } else if (kind == 2) {
                    if (i + 7 > n_all) fail("malformed profile");
                    gp_Pnt a = P(prof[i + 1], prof[i + 2]), m = P(prof[i + 3], prof[i + 4]), b = P(prof[i + 5], prof[i + 6]);
                    given_start = a;
                    joined(a, b);
                    // An arc that is as good as straight (it leaves its chord by less than the tolerance of the kernel, or its radius is above a kilometre) is a line: the circle through
                    // three points that are nearly in a line is not known well, and its ends would not be where the points are.
                    const double chord = a.Distance(b);
                    if (chord < 1e-9) fail("zero-length arc in profile");
                    const double rise = gp_Vec(a, m).Crossed(gp_Vec(a, b)).Magnitude() / chord;
                    const double radius = rise > 0.0 ? chord * chord / (8.0 * rise) + rise / 2.0 : 1e300;
                    if (rise < 1e-7 || radius > 1e6) {
                        e = BRepBuilderAPI_MakeEdge(a, b);
                    } else {
                        GC_MakeArcOfCircle arc(a, m, b);
                        if (!arc.IsDone()) fail("degenerate arc in profile");
                        Handle(Geom_Circle) circ = Handle(Geom_Circle)::DownCast(arc.Value()->BasisCurve());
                        if (sweep != 0.0 && !circ.IsNull() && circ->Axis().Direction().Dot(axis_of_circles) < 0.0) {
                            // the same arc on the circle of the other axis, from b to a, turned round so that it still runs from a to b
                            gp_Circ c2(gp_Ax2(circ->Location(), axis_of_circles, circ->XAxis().Direction()), circ->Radius());
                            BRepBuilderAPI_MakeEdge me(c2, b, a);
                            if (!me.IsDone()) fail("degenerate arc in profile");
                            e = TopoDS::Edge(me.Edge().Reversed());
                        } else {
                            e = BRepBuilderAPI_MakeEdge(arc.Value());
                        }
                    }
                    i += 7;
                } else if (kind == 3) {
                    if (i + 4 > n_all) fail("malformed profile");
                    if (!(prof[i + 3] > 0)) fail("circle radius must be positive");
                    // the start (the seam) stays where the plane of the sketch puts it (the X direction that gp_Ax2 chooses for the normal): scripts and
                    // the agent pick edges near it ("near" takes the middle of the ends of an edge, which for a circle is that point)
                    const gp_Pnt centre = P(prof[i + 1], prof[i + 2]);
                    gp_Dir seam = gp_Ax2(centre, n).XDirection();
                    // a pull made again with the seams on the other side (R3-6): the merge with the round wall of a body failed for some places of the seam
                    if (seam_turn != 0.0) seam = seam.Rotated(gp_Ax1(gp::Origin(), n), seam_turn);
                    gp_Circ c(gp_Ax2(centre, axis_of_circles, seam), prof[i + 3]);
                    e = BRepBuilderAPI_MakeEdge(c);
                    i += 4;
                } else if (kind == 4 || kind == 5) {
                    const size_t need = kind == 4 ? 7 : 9;
                    if (i + need > n_all) fail("malformed profile");
                    const size_t np = kind == 4 ? 3 : 4;
                    TColgp_Array1OfPnt poles(1, (int)np);
                    for (size_t k = 0; k < np; ++k) poles.SetValue((int)k + 1, P(prof[i + 1 + 2 * k], prof[i + 2 + 2 * k]));
                    given_start = poles.Value(1);
                    joined(poles.ChangeValue(1), poles.ChangeValue((int)np));
                    if (poles.Value(1).Distance(poles.Value((int)np)) < 1e-9) fail("zero-length curve in profile");
                    Handle(Geom_BezierCurve) bc = new Geom_BezierCurve(poles);
                    BRepBuilderAPI_MakeEdge me(bc);
                    if (!me.IsDone()) fail("a curve of the profile could not be made");
                    e = me.Edge();
                    i += need;
                } else if (kind == 6) {
                    if (i + 2 > n_all) fail("malformed profile");
                    const int np = (int)prof[i + 1];
                    if (np < 4 || (size_t)(i + 2 + 2 * np + (np - 1)) > n_all) fail("malformed profile");
                    TColgp_Array1OfPnt poles(1, np);
                    for (int k = 0; k < np; ++k) poles.SetValue(k + 1, P(prof[i + 2 + 2 * k], prof[i + 3 + 2 * k]));
                    given_start = poles.Value(1);
                    if (count > 1) joined(poles.ChangeValue(1), poles.ChangeValue(np));
                    const int nk = np - 1;
                    TColStd_Array1OfReal knots(1, nk);
                    TColStd_Array1OfInteger mults(1, nk);
                    for (int k = 0; k < nk; ++k) {
                        knots.SetValue(k + 1, prof[i + 2 + 2 * np + k]);
                        mults.SetValue(k + 1, (k == 0 || k == nk - 1) ? 3 : 1);
                    }
                    Handle(Geom_BSplineCurve) bs = new Geom_BSplineCurve(poles, knots, mults, 2);
                    BRepBuilderAPI_MakeEdge me(bs);
                    if (!me.IsDone()) fail("a curve of the profile could not be made");
                    e = me.Edge();
                    i += 2 + 2 * np + nk;
                } else if (kind == 7) {
                    // one smooth curve through points
                    if (i + 7 > n_all) fail("malformed profile");
                    const int np = (int)prof[i + 1];
                    const bool closed = prof[i + 2] > 0.5;
                    if (np < 2 || (closed && np < 3) || (size_t)(i + 7 + 2 * np) > n_all) fail("malformed profile");
                    Handle(TColgp_HArray1OfPnt) pts = new TColgp_HArray1OfPnt(1, np);
                    for (int k = 0; k < np; ++k) pts->SetValue(k + 1, P(prof[i + 7 + 2 * k], prof[i + 8 + 2 * k]));
                    given_start = pts->Value(1);
                    if (!closed) joined(pts->ChangeValue(1), pts->ChangeValue(np));
                    // the parameter of a point is the length of the chords up to it
                    Handle(TColStd_HArray1OfReal) par = new TColStd_HArray1OfReal(1, closed ? np + 1 : np);
                    double run = 0.0;
                    par->SetValue(1, 0.0);
                    for (int k = 2; k <= np; ++k) {
                        run += pts->Value(k).Distance(pts->Value(k - 1));
                        par->SetValue(k, run);
                    }
                    if (closed) par->SetValue(np + 1, run + pts->Value(np).Distance(pts->Value(1)));
                    GeomAPI_Interpolate ip(pts, par, closed, 1e-9);
                    if (!closed) {
                        // the directions at the ends, in the plane of the profile
                        gp_Pnt o = P(0, 0);
                        gp_Vec t0(o, P(prof[i + 3], prof[i + 4])), t1(o, P(prof[i + 5], prof[i + 6]));
                        if (t0.Magnitude() > 1e-12 && t1.Magnitude() > 1e-12) ip.Load(t0.Normalized(), t1.Normalized(), Standard_False);
                    }
                    ip.Perform();
                    if (!ip.IsDone()) fail("a smooth curve of the profile could not be made");
                    BRepBuilderAPI_MakeEdge me(ip.Curve());
                    if (!me.IsDone()) fail("a curve of the profile could not be made");
                    e = me.Edge();
                    i += 7 + 2 * np;
                } else {
                    fail("unknown profile segment kind");
                }
                // where this piece starts and ends as the kernel made it
                TopoDS_Vertex v0, v1;
                TopExp::Vertices(e, v0, v1, Standard_True);
                gp_Pnt e0 = v0.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(v0), e1 = v1.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(v1);
                mw.Add(e);
                if (!mw.IsDone()) {
                    // which pieces do not meet, and by how much (the points as they were given: what the person can look for in the sketch)
                    const double gap = have_prev ? given_start.Distance(prev_end) : 0.0;
                    char msg[320];
                    snprintf(msg, sizeof msg,
                             "profile segments do not connect: segment %zu of %zu starts %.3g mm from the end of segment %zu (ends closer than %.5f mm are joined; draw the pieces end to end, or use join_ends with max_gap above the gap)",
                             s + 1, count, gap, s, JOIN);
                    fail(msg);
                }
                if (!have_prev) first_start = e0;
                prev_end = e1;
                have_prev = true;
            }
            if (!mw.IsDone()) fail("empty profile loop");
            if (!mw.Wire().Closed()) fail("profile loop is not closed");
            wires.push_back(mw.Wire());
        }
        if (wires.empty()) fail("empty profile");
        BRepBuilderAPI_MakeFace mf(gp_Pln(ax), wires[0]);
        if (!mf.IsDone()) fail("cannot build a face from the outer loop");
        for (size_t k = 1; k < wires.size(); ++k) {
            TopoDS_Wire w = wires[k];
            mf.Add(w);
        }
        TopoDS_Face f = mf.Face();
        ShapeFix_Face fixer(f);
        fixer.FixOrientation();
        fixer.Perform();
        f = fixer.Face();
        // Inner loops must run opposite to the outer one: let OCCT fix orientation.
        return wrap(f);
    });
}

std::shared_ptr<Shape> prism(const Shape& shape, std::array<double, 3> v) {
    return guarded("prism", [&] {
        gp_Vec vec(v[0], v[1], v[2]);
        if (vec.Magnitude() < 1e-9) fail("extrusion length is zero");
        BRepPrimAPI_MakePrism mk(shape.s, vec);
        mk.Build();
        if (!mk.IsDone()) fail("extrusion failed");
        return wrap(mk.Shape());
    });
}

/// R3-6: the shape with every face whose surface has a left-handed frame (a cylinder, a cone, a sphere, a torus or a plane) put on the same surface of a
/// right-handed frame, the faces and their order kept; a null pointer when it has none. The side of the prism of a sketch made before R3-6 is such a cylinder,
/// and lying on the cylinder of a body that was turned its merge came out turned inside out in either order.
std::shared_ptr<Shape> direct_faces(const Shape& shape) {
    return guarded("direct_faces", [&]() -> std::shared_ptr<Shape> {
        bool any = false;
        for (TopExp_Explorer ex(shape.s, TopAbs_FACE); ex.More() && !any; ex.Next()) {
            Handle(Geom_Surface) g = BRep_Tool::Surface(TopoDS::Face(ex.Current()));
            while (!g.IsNull() && g->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface)))
                g = Handle(Geom_RectangularTrimmedSurface)::DownCast(g)->BasisSurface();
            Handle(Geom_ElementarySurface) el = Handle(Geom_ElementarySurface)::DownCast(g);
            any = !el.IsNull() && !el->Position().Direct();
        }
        if (!any) return nullptr;
        TopoDS_Shape r = ShapeCustom::DirectFaces(shape.s);
        if (r.IsNull()) return nullptr;
        return wrap(r);
    });
}

std::shared_ptr<Shape> revolve(const Shape& shape, std::array<double, 3> p, std::array<double, 3> d, double angle) {
    return guarded("revolve", [&] {
        gp_Vec dir(d[0], d[1], d[2]);
        if (dir.Magnitude() < 1e-9) fail("the axis has no direction");
        BRepPrimAPI_MakeRevol mk(shape.s, gp_Ax1(gp_Pnt(p[0], p[1], p[2]), gp_Dir(dir)), angle);
        mk.Build();
        if (!mk.IsDone()) fail("revolve failed");
        return wrap(mk.Shape());
    });
}

/// Rigid motion: rotation by `angle` about the axis through `pivot` with direction `axis`, then translation.
OpResult transform_shape(const Shape& sh, std::array<double, 3> pivot, std::array<double, 3> axis, double angle,
                         std::array<double, 3> t) {
    return guarded("transform", [&] {
        gp_Trsf rot;
        gp_Vec ad(axis[0], axis[1], axis[2]);
        if (std::fabs(angle) > 1e-12 && ad.Magnitude() > 1e-9) {
            rot.SetRotation(gp_Ax1(gp_Pnt(pivot[0], pivot[1], pivot[2]), gp_Dir(ad)), angle);
        }
        gp_Trsf tr;
        tr.SetTranslation(gp_Vec(t[0], t[1], t[2]));
        gp_Trsf all = tr * rot;
        BRepBuilderAPI_Transform mk(sh.s, all, true);
        if (!mk.IsDone()) fail("the move failed");
        OpResult r;
        r.shape = wrap(mk.Shape());
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

/// Mirror image about the plane through `point` with the normal `normal` (a new shape; the faces of the result keep the order of the faces of the original).
std::shared_ptr<Shape> compound_append(const Shape& acc, const Shape& s, bool first) {
    return guarded("compound", [&] {
        BRep_Builder bb;
        TopoDS_Compound comp;
        bb.MakeCompound(comp);
        if (!first) {
            for (TopExp_Explorer ex(acc.s, TopAbs_SOLID); ex.More(); ex.Next()) bb.Add(comp, ex.Current());
        }
        for (TopExp_Explorer ex(s.s, TopAbs_SOLID); ex.More(); ex.Next()) bb.Add(comp, ex.Current());
        return wrap(comp);
    });
}

OpResult mirror_shape(const Shape& sh, std::array<double, 3> point, std::array<double, 3> normal) {
    return guarded("mirror", [&] {
        gp_Vec nv(normal[0], normal[1], normal[2]);
        if (nv.Magnitude() < 1e-9) fail("the mirror plane has no normal");
        gp_Trsf tr;
        tr.SetMirror(gp_Ax2(gp_Pnt(point[0], point[1], point[2]), gp_Dir(nv)));
        BRepBuilderAPI_Transform mk(sh.s, tr, true);
        if (!mk.IsDone()) fail("the mirroring failed");
        OpResult r;
        r.shape = wrap(mk.Shape());
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

/// The shape scaled about `centre` by `f` in x, y and z. Equal factors keep the exact surfaces (a cylinder stays a cylinder); different ones turn them into
/// general surfaces (a circle becomes an ellipse). The faces of the result are tied to the faces of the original through the history, like for a mirror image.
OpResult scale_shape(const Shape& sh, std::array<double, 3> centre, std::array<double, 3> f) {
    return guarded("scale", [&] {
        for (int i = 0; i < 3; ++i) if (!(f[i] > 1e-6)) fail("the scale factors must be positive numbers");
        OpResult r;
        const bool same = std::abs(f[0] - f[1]) < 1e-12 && std::abs(f[1] - f[2]) < 1e-12;
        if (same) {
            gp_Trsf tr;
            tr.SetScale(gp_Pnt(centre[0], centre[1], centre[2]), f[0]);
            BRepBuilderAPI_Transform mk(sh.s, tr, true);
            if (!mk.IsDone()) fail("the scaling failed");
            r.shape = wrap(mk.Shape());
            for (int i = 1; i <= sh.faces.Extent(); ++i) {
                const TopoDS_Shape& fc = sh.faces.FindKey(i);
                for (const TopoDS_Shape& g : mk.Modified(fc)) {
                    int idx = r.shape->faces.FindIndex(g);
                    if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
                }
            }
        } else {
            gp_GTrsf gt;
            gt.SetVectorialPart(gp_Mat(f[0], 0, 0, 0, f[1], 0, 0, 0, f[2]));
            gt.SetTranslationPart(gp_XYZ(centre[0] * (1 - f[0]), centre[1] * (1 - f[1]), centre[2] * (1 - f[2])));
            // a body that was meshed for the display carries its triangles: they are not scaled with the geometry, so the copy is made without them
            BRepBuilderAPI_Copy plain(sh.s, true, false);
            BRepBuilderAPI_GTransform mk(plain.Shape(), gt, true);
            if (!mk.IsDone()) fail("the scaling failed");
            r.shape = wrap(mk.Shape());
            for (int i = 1; i <= sh.faces.Extent(); ++i) {
                const TopoDS_Shape& fc = sh.faces.FindKey(i);
                for (const TopoDS_Shape& g1 : plain.Modified(fc)) {
                    for (const TopoDS_Shape& g : mk.Modified(g1)) {
                        int idx = r.shape->faces.FindIndex(g);
                        if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
                    }
                }
            }
        }
        return r;
    });
}

// The integral of the volume of the kernel is not right for every body with freeform faces. It takes a fixed number of points along a wall pulled or turned from one curve
// through many points, whatever the number of the pieces of the curve (the prism of an ellipse of the half axes 30 and 12 came out 1.6 % too small, with any number of points
// on the curve), and it was far off for the offset of such a prism and for what a cut or a merge with it gave (a rib of 5 749 mm3 grown by 0.1 mm all round was measured as
// 5 778 instead of about 6 200, the part it shares with a skin as a negative volume). The body cut into pieces that are polynomials (one piece of a curve between two of its
// knots, one patch of a surface) is integrated right piece by piece in the first case, but not in every case either.
// So a body with a freeform face is measured three ways: the plain integral, and the volume of triangles on a copy of the body (a thousandth of its size: not exact, never far
// off). Where the two agree within half a percent the plain integral is taken. Where they do not, finer triangles (a four-thousandth of the size) decide: the plain integral if
// it agrees with them within two thousandths, else the integral over the pieces if that does, else the finer triangles themselves.
static bool has_freeform_face(const TopoDS_Shape& s) {
    for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
        BRepAdaptor_Surface f(TopoDS::Face(ex.Current()), Standard_False);
        switch (f.GetType()) {
            case GeomAbs_Plane:
            case GeomAbs_Cylinder:
            case GeomAbs_Cone:
            case GeomAbs_Sphere:
            case GeomAbs_Torus:
                break;
            default:
                return true;
        }
    }
    return false;
}

// A wall pulled or turned from one cubic curve through many points: the case in which the integral over polynomial pieces is the right one.
static bool has_curve_wall(const TopoDS_Shape& s) {
    for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
        BRepAdaptor_Surface f(TopoDS::Face(ex.Current()), Standard_False);
        const GeomAbs_SurfaceType t = f.GetType();
        if (t != GeomAbs_SurfaceOfExtrusion && t != GeomAbs_SurfaceOfRevolution) continue;
        Handle(Adaptor3d_Curve) c = f.BasisCurve();
        if (!c.IsNull() && c->GetType() == GeomAbs_BSplineCurve && c->Degree() == 3 && c->NbKnots() > 12) return true;
    }
    return false;
}

// Whether the triangles of a face lie far off it (R3-7). The mesher can hand back a face whose middle it did not divide, without any mark of an error: on a round wire wound on a
// cone, asked for 0.003 mm, triangles went straight across the tube and the face had 75 % of its area; no edge was open, so nothing noticed. The largest triangles of the face are
// looked at (those that go across are the largest): when the surface is more than five times the asked deviation from the middle of one, the area of the face decides, which the
// triangles must have to 3 %. A coarse mesh of a small round face stays within its deviation and is left alone.
static bool triangles_off(const TopoDS_Face& f, double linear) {
    TopLoc_Location loc;
    Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(f, loc);
    if (tri.IsNull() || !tri->HasUVNodes() || tri->NbTriangles() < 8) return false;
    BRepAdaptor_Surface sf(f, Standard_False);
    if (sf.GetType() == GeomAbs_Plane) return false;
    const gp_Trsf tr = loc.Transformation();
    const double k = std::abs(tr.ScaleFactor());
    double area = 0.0;
    std::array<std::pair<double, int>, 12> largest;
    largest.fill({0.0, 0});
    for (int t = 1; t <= tri->NbTriangles(); ++t) {
        int a, b, c;
        tri->Triangle(t).Get(a, b, c);
        const gp_Pnt pa = tri->Node(a);
        const double s = 0.5 * gp_Vec(pa, tri->Node(b)).Crossed(gp_Vec(pa, tri->Node(c))).Magnitude();
        area += s;
        auto least = std::min_element(largest.begin(), largest.end());
        if (s > least->first) *least = {s, t};
    }
    area *= k * k;
    double off = 0.0;
    for (const auto& l : largest) {
        if (l.second == 0) continue;
        int a, b, c;
        tri->Triangle(l.second).Get(a, b, c);
        const gp_XY uv = (tri->UVNode(a).XY() + tri->UVNode(b).XY() + tri->UVNode(c).XY()) / 3.0;
        const gp_XYZ m = (tri->Node(a).XYZ() + tri->Node(b).XYZ() + tri->Node(c).XYZ()) / 3.0;
        off = std::max(off, sf.Value(uv.X(), uv.Y()).Distance(gp_Pnt(m).Transformed(tr)));
    }
    if (off <= 5.0 * linear) return false;
    GProp_GProps g;
    BRepGProp::SurfaceProperties(f, g, 1e-3);
    return area < 0.97 * std::abs(g.Mass());
}

// The mesher, and the faces it left far off (`triangles_off`) once more. What makes it leave them is the coarse angle that the middle of a face is allowed (`AngleInterior`): with the
// angle of the edges the same faces come out right (a middle asked for up to 30 % finer with the coarse angle did not help). That angle for every face would make the long swept
// faces of a thread several times as heavy, so only the faces that need it get it. The other faces and the divided edges stay as they are, so the mesh stays closed. One try: the
// call always ends. Returns how many faces are still off.
template <typename I>
static int run_mesher(const TopoDS_Shape& s, IMeshTools_Parameters mp, const opencascade::handle<I>& ind) {
    BRepMesh_IncrementalMesh(s, mp, ind->Start());
    if (ind->UserBreak()) return 0;
    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(s, TopAbs_FACE, faces);
    std::vector<TopoDS_Face> bad;
    for (int i = 1; i <= faces.Extent(); ++i) {
        const TopoDS_Face& f = TopoDS::Face(faces.FindKey(i));
        if (triangles_off(f, mp.Deflection)) bad.push_back(f);
    }
    if (bad.empty() || ind->UserBreak()) return 0;
    BRep_Builder bb;
    TopLoc_Location loc;
    std::vector<Handle(Poly_Triangulation)> before;
    for (const TopoDS_Face& f : bad) {
        before.push_back(BRep_Tool::Triangulation(f, loc));
        bb.UpdateFace(f, Handle(Poly_Triangulation)());
    }
    mp.AngleInterior = mp.Angle;
    BRepMesh_IncrementalMesh(s, mp, ind->Start());
    if (ind->UserBreak()) return 0;
    int left = 0;
    for (size_t i = 0; i < bad.size(); ++i) {
        if (BRep_Tool::Triangulation(bad[i], loc).IsNull()) bb.UpdateFace(bad[i], before[i]);
        if (triangles_off(bad[i], mp.Deflection)) left += 1;
    }
    journal_append("kernel mesh: " + std::to_string(bad.size()) + " faces came back far off their surface at " + std::to_string(mp.Deflection) + " mm; made again, " +
                   std::to_string(left) + " still off");
    return left;
}

// A copy of the shape with triangles on it (`part` of its size is the largest distance of a triangle from the surface).
static TopoDS_Shape with_triangles(const TopoDS_Shape& s, double part) {
    BRepBuilderAPI_Copy copy(s, Standard_True, Standard_False);
    TopoDS_Shape c = copy.Shape();
    Bnd_Box box;
    BRepBndLib::Add(c, box);
    const double size = box.IsVoid() ? 1.0 : std::sqrt(box.SquareExtent());
    std::unique_lock<std::recursive_timed_mutex> pool;
    // a measurement: it waits for the pool (a mesh for the view takes seconds at most); on one thread it would take ten times as long
    check_abandoned();
    const bool parallel = pool_for_mesh(pool, 60000, "measuring mesh");
    IMeshTools_Parameters mp;
    mp.Deflection = std::max(size * part, 1e-5);
    mp.Angle = 0.1;
    mp.Relative = Standard_False;
    mp.InParallel = parallel ? Standard_True : Standard_False;
    // a measurement nobody waits for any more stops
    Handle(AbandonIndicator) ind = new AbandonIndicator();
    ind->flag = t_abandoned;
    run_mesher(c, mp, ind);
    check_abandoned();
    return c;
}

static TopoDS_Shape polynomial_pieces(const TopoDS_Shape& s) {
    // (on a copy: the tool repairs what it cuts, and the body itself must stay as it is)
    BRepBuilderAPI_Copy copy(s, Standard_True, Standard_False);
    ShapeUpgrade_ShapeConvertToBezier cut(copy.Shape());
    cut.Set2dConversion(Standard_True);
    cut.Set3dConversion(Standard_True);
    cut.SetSurfaceConversion(Standard_True);
    cut.SetExtrusionMode(Standard_True);
    cut.SetRevolutionMode(Standard_True);
    cut.SetBSplineMode(Standard_True);
    cut.SetPlaneMode(Standard_False);
    if (!cut.Perform()) return TopoDS_Shape();
    return cut.Result();
}

// The volume between the triangles of a shape and its surfaces (R4-2). The triangles of a round face lie inside it: with the angle that the mesher allows, those of a thin wire hold 0.4 to
// 1 % less than the wire however fine the deviation asked for is, and right volumes were thrown away for that. Over a small triangle the surface is a quadratic bump that is zero at the
// corners; its mean height is three quarters of its height over the middle, so one point of the surface for every triangle gives what is missing, two orders finer than the triangles.
static double over_triangles(const TopoDS_Shape& c) {
    double sum = 0.0;
    for (TopExp_Explorer ex(c, TopAbs_FACE); ex.More(); ex.Next()) {
        const TopoDS_Face& f = TopoDS::Face(ex.Current());
        TopLoc_Location loc;
        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(f, loc);
        if (tri.IsNull() || !tri->HasUVNodes()) continue;
        BRepAdaptor_Surface sf(f, Standard_False);
        if (sf.GetType() == GeomAbs_Plane) continue;
        const gp_Trsf tr = loc.Transformation();
        double face = 0.0;
        for (int t = 1; t <= tri->NbTriangles(); ++t) {
            int a, b, d;
            tri->Triangle(t).Get(a, b, d);
            const gp_XYZ pa = tri->Node(a).Transformed(tr).XYZ(), pb = tri->Node(b).Transformed(tr).XYZ(), pd = tri->Node(d).Transformed(tr).XYZ();
            const gp_XY uv = (tri->UVNode(a).XY() + tri->UVNode(b).XY() + tri->UVNode(d).XY()) / 3.0;
            const gp_XYZ up = sf.Value(uv.X(), uv.Y()).XYZ() - (pa + pb + pd) / 3.0;
            face += 0.375 * up.Dot((pb - pa).Crossed(pd - pa));
        }
        sum += f.Orientation() == TopAbs_REVERSED ? -face : face;
    }
    return sum;
}

// The volume by the triangles of `c`, completed by `over_triangles`; `v` gets the properties of the triangles, scaled to it.
static double triangle_volume(const TopoDS_Shape& c, GProp_GProps& v) {
    GProp_GProps t;
    BRepGProp::VolumeProperties(c, t, Standard_False, Standard_False, Standard_True);
    const double flat = t.Mass(), over = over_triangles(c);
    // (a bump of more than a tenth is no small triangle any more: then the triangles speak for themselves)
    const double whole = std::abs(over) < 0.1 * std::abs(flat) ? flat + over : flat;
    v = GProp_GProps();
    if (flat > 0.0 && whole > 0.0) v.Add(t, whole / flat);
    else v = t;
    return v.Mass();
}

// The shape to measure (see above) and whether it is to be measured by its triangles.
static TopoDS_Shape measurable(const TopoDS_Shape& s, bool& by_triangles) {
    by_triangles = false;
    if (!has_freeform_face(s)) return s;
    try {
        GProp_GProps plain, tri;
        BRepGProp::VolumeProperties(s, plain);
        TopoDS_Shape coarse = with_triangles(s, 1e-3);
        const double a = plain.Mass(), t = triangle_volume(coarse, tri);
        if (std::abs(a - t) <= 0.002 * std::abs(t)) return s;
        // they differ: the coarse triangles may be the ones that are off (a small round part), so finer ones decide
        TopoDS_Shape fine = with_triangles(s, 2.5e-4);
        GProp_GProps trif;
        const double tf = triangle_volume(fine, trif);
        const double within = 0.002 * std::abs(tf);
        if (std::abs(a - tf) <= within) return s;
        if (has_curve_wall(s)) try {
            TopoDS_Shape pieces = polynomial_pieces(s);
            if (!pieces.IsNull()) {
                GProp_GProps cutv;
                BRepGProp::VolumeProperties(pieces, cutv);
                if (std::abs(cutv.Mass() - tf) <= within) return pieces;
            }
        } catch (const Standard_Failure&) {
        }
        by_triangles = true;
        return fine;
    } catch (const Standard_Failure&) {
        return s;
    }
}

static void volume_props(const TopoDS_Shape& s, GProp_GProps& v) {
    bool tri = false;
    TopoDS_Shape m = measurable(s, tri);
    if (tri) triangle_volume(m, v);
    else BRepGProp::VolumeProperties(m, v);
}

/// A solid from flat faces given as loops of points (the first loop of a face is its outline, the others are holes). The faces are made of shared edges (an edge
/// between two points is one edge for every face that has it), so they close without sewing; the closed shell is made a solid with a positive volume.
/// A face whose outline is not flat enough is made of the triangles it had (`fallback_*`).
std::shared_ptr<Shape> solid_from_polygons(rust::Slice<const double> pts, rust::Slice<const uint32_t> loop_vertices, rust::Slice<const uint32_t> loop_offsets,
                                           rust::Slice<const uint32_t> face_offsets, rust::Slice<const double> point_tol,
                                           rust::Slice<const uint32_t> fallback_vertices, rust::Slice<const uint32_t> fallback_offsets, double tol) {
    return guarded("solid_from_polygons", [&] {
        const auto t_start = std::chrono::steady_clock::now();
        auto since = [&] { return std::chrono::duration<double>(std::chrono::steady_clock::now() - t_start).count(); };
        const size_t np = pts.size() / 3;
        BRep_Builder bb;
        std::vector<TopoDS_Vertex> verts(np);
        std::vector<bool> made(np, false);
        auto ptol = [&](uint32_t i) { return point_tol.size() > i ? std::max(point_tol[i], tol) : tol; };
        auto vertex = [&](uint32_t i) -> TopoDS_Vertex {
            if (!made[i]) {
                bb.MakeVertex(verts[i], gp_Pnt(pts[3 * i], pts[3 * i + 1], pts[3 * i + 2]), ptol(i));
                made[i] = true;
            }
            return verts[i];
        };
        std::unordered_map<uint64_t, TopoDS_Edge> edges;
        auto edge = [&](uint32_t a, uint32_t b) -> TopoDS_Edge {
            const uint32_t lo = std::min(a, b), hi = std::max(a, b);
            const uint64_t key = (uint64_t(lo) << 32) | hi;
            auto it = edges.find(key);
            if (it == edges.end()) {
                BRepBuilderAPI_MakeEdge me(vertex(lo), vertex(hi));
                if (!me.IsDone()) {
                    const double dx = pts[3 * lo] - pts[3 * hi], dy = pts[3 * lo + 1] - pts[3 * hi + 1], dz = pts[3 * lo + 2] - pts[3 * hi + 2];
                    fail(std::string("two points of a face are the same point (points ") + std::to_string(lo) + " and " + std::to_string(hi) + ", distance " + std::to_string(std::sqrt(dx * dx + dy * dy + dz * dz)) + ", tolerances " + std::to_string(ptol(lo)) + " " + std::to_string(ptol(hi)) + ")");
                }
                TopoDS_Edge e = me.Edge();
                bb.UpdateEdge(e, std::max(ptol(lo), ptol(hi)));
                it = edges.emplace(key, e).first;
            }
            return a < b ? it->second : TopoDS::Edge(it->second.Reversed());
        };
        // the wire is put together edge by edge without the connection checks of BRepBuilderAPI_MakeWire: those take two different points that lie within each other's
        // tolerance for one and replace an edge by a copy with other vertices, and the neighbouring face no longer shares it (a hole in the shell). Here the vertices are
        // the shared ones by construction.
        auto wire_of = [&](const uint32_t* v, size_t n) -> TopoDS_Wire {
            TopoDS_Wire w;
            bb.MakeWire(w);
            for (size_t k = 0; k < n; ++k) bb.Add(w, edge(v[k], v[(k + 1) % n]));
            w.Closed(Standard_True);
            return w;
        };
        // every edge is made before any face: building a face may raise the tolerance of the points, and an edge cannot be made between points that are
        // closer than their tolerances
        for (size_t l = 0; l + 1 < loop_offsets.size(); ++l) {
            const uint32_t b0 = loop_offsets[l], n0 = loop_offsets[l + 1] - b0;
            for (uint32_t k = 0; k < n0; ++k) edge(loop_vertices[b0 + k], loop_vertices[b0 + (k + 1) % n0]);
        }
        for (size_t k = 0; k + 1 < fallback_offsets.size(); ++k) {
            for (uint32_t t = fallback_offsets[k]; t < fallback_offsets[k + 1]; ++t) {
                for (int c = 0; c < 3; ++c) edge(fallback_vertices[3 * t + c], fallback_vertices[3 * t + (c + 1) % 3]);
            }
        }
        if (std::getenv("ROLIDIUM_DEBUG_CONVERT")) std::fprintf(stderr, "polygons: edges made at %.2f s\n", since());
        TopoDS_Shell shell;
        bb.MakeShell(shell);
        size_t added = 0;
        size_t via_fallback = 0;
        std::vector<std::pair<TopoDS_Shape, size_t>> origin;
        const size_t nf = face_offsets.size() - 1;
        for (size_t f = 0; f < nf; ++f) {
            if ((f & 15) == 0) check_cancelled();
            if (face_offsets[f] == face_offsets[f + 1]) continue;
            bool made_face = false;
            try {
                const uint32_t l0 = face_offsets[f];
                BRepBuilderAPI_MakeFace mf(wire_of(&loop_vertices[loop_offsets[l0]], loop_offsets[l0 + 1] - loop_offsets[l0]), Standard_True);
                if (mf.IsDone()) {
                    for (uint32_t l = l0 + 1; l < face_offsets[f + 1]; ++l) {
                        mf.Add(wire_of(&loop_vertices[loop_offsets[l]], loop_offsets[l + 1] - loop_offsets[l]));
                    }
                    // a face of one loop needs no healing (the shell is oriented afterwards); one with holes is healed (the orientation of the holes), and a face whose outline
                    // touches itself is split into several by that: all of them belong to the shell
                    TopoDS_Shape healed = mf.Face();
                    if (face_offsets[f + 1] - face_offsets[f] > 1) {
                        ShapeFix_Face fix(mf.Face());
                        fix.FixOrientation();
                        fix.Perform();
                        healed = fix.Result();
                    }
                    int got = 0;
                    for (TopExp_Explorer fx(healed, TopAbs_FACE); fx.More(); fx.Next()) {
                        bb.Add(shell, fx.Current());
                        origin.emplace_back(fx.Current(), f);
                        ++added;
                        ++got;
                    }
                    if (got != 1 && std::getenv("ROLIDIUM_DEBUG_SURFACES")) std::fprintf(stderr, "polygons: face %d came out of the healing as %d faces (%d loops)\n", (int)f, got, (int)(face_offsets[f + 1] - face_offsets[f]));
                    made_face = true;
                }
            } catch (...) {
            }
            if (!made_face && std::getenv("ROLIDIUM_DEBUG_SURFACES")) std::fprintf(stderr, "polygons: face %d (%d loops) could not be made as a face\n", (int)f, (int)(face_offsets[f + 1] - face_offsets[f]));
            if (!made_face) {
                ++via_fallback;
                if (fallback_offsets[f] == fallback_offsets[f + 1]) fail("a flat face could not be made (its outline is not flat within the tolerance)");
                for (uint32_t k = fallback_offsets[f]; k < fallback_offsets[f + 1]; ++k) {
                    uint32_t v[3] = {fallback_vertices[3 * k], fallback_vertices[3 * k + 1], fallback_vertices[3 * k + 2]};
                    BRepBuilderAPI_MakeFace mt(wire_of(v, 3), Standard_True);
                    if (!mt.IsDone()) continue;
                    ShapeFix_Face fix(mt.Face());
                    fix.FixOrientation();
                    fix.Perform();
                    for (TopExp_Explorer fx(fix.Result(), TopAbs_FACE); fx.More(); fx.Next()) {
                        bb.Add(shell, fx.Current());
                        origin.emplace_back(fx.Current(), f);
                        ++added;
                    }
                }
            }
        }
        if (added == 0) fail("there are no faces");
        if (std::getenv("ROLIDIUM_DEBUG_SURFACES")) {
            TopTools_IndexedDataMapOfShapeListOfShape em;
            TopExp::MapShapesAndAncestors(shell, TopAbs_EDGE, TopAbs_FACE, em);
            std::map<int, int> by_faces;
            for (int i = 1; i <= em.Extent(); ++i) by_faces[em.FindFromIndex(i).Extent()]++;
            for (auto& kv : by_faces) std::fprintf(stderr, "polygons: %d edges with %d faces\n", kv.second, kv.first);
            int shown = 0;
            for (int i = 1; i <= em.Extent() && shown < 12; ++i) {
                if (em.FindFromIndex(i).Extent() != 1) continue;
                const TopoDS_Edge& fe = TopoDS::Edge(em.FindKey(i));
                TopoDS_Vertex v0, v1;
                TopExp::Vertices(fe, v0, v1);
                gp_Pnt a = BRep_Tool::Pnt(v0), b = BRep_Tool::Pnt(v1);
                size_t of = 0;
                for (auto& o : origin) if (o.first.IsSame(em.FindFromIndex(i).First())) of = o.second;
                std::fprintf(stderr, "polygons: free edge (%g %g %g) - (%g %g %g) length %g, face %d with %d loops, tolerances %g %g\n", a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z(), a.Distance(b), (int)of, (int)(face_offsets[of + 1] - face_offsets[of]), BRep_Tool::Tolerance(v0), BRep_Tool::Tolerance(v1));
                ++shown;
            }
            TopTools_IndexedMapOfShape fm;
            TopExp::MapShapes(shell, TopAbs_FACE, fm);
            std::vector<int> parent(fm.Extent() + 1);
            for (int i = 0; i <= fm.Extent(); ++i) parent[i] = i;
            std::function<int(int)> find = [&](int x) { return parent[x] == x ? x : parent[x] = find(parent[x]); };
            for (int i = 1; i <= em.Extent(); ++i) {
                int first = 0;
                for (const TopoDS_Shape& f : em.FindFromIndex(i)) {
                    int k = fm.FindIndex(f);
                    if (!first) first = k; else parent[find(k)] = find(first);
                }
            }
            std::map<int, int> sizes;
            for (int i = 1; i <= fm.Extent(); ++i) sizes[find(i)]++;
            std::fprintf(stderr, "polygons: %d faces in %d pieces, %d made of triangles\n", (int)fm.Extent(), (int)sizes.size(), (int)via_fallback);
        }
        if (std::getenv("ROLIDIUM_DEBUG_CONVERT")) std::fprintf(stderr, "polygons: faces made at %.2f s\n", since());
        {
            // the shell as built: an edge that belongs to one face only is a hole in it (the faces were made of shared edges, so the faces do not close only when the
            // points are closer together than their tolerances: parts as thin as the accuracy). Saying so now saves the checks, which take minutes on a big shell.
            TopTools_IndexedDataMapOfShapeListOfShape em;
            TopExp::MapShapesAndAncestors(shell, TopAbs_EDGE, TopAbs_FACE, em);
            int open_edges = 0;
            for (int i = 1; i <= em.Extent(); ++i) if (em.FindFromIndex(i).Extent() == 1) ++open_edges;
            if (open_edges > 0) {
                fail("the flat faces do not close (" + std::to_string(open_edges) + " edges belong to one face only; the part has details as small as the accuracy)");
            }
        }
        ShapeFix_Shell fs(shell);
        fs.FixFaceOrientation(shell);
        fs.Perform(progress());
        check_cancelled();
        TopoDS_Shell fixed = fs.Shell();
        check_cancelled();
        ShapeFix_Solid fsol;
        TopoDS_Solid solid = fsol.SolidFromShell(fixed);
        // the volume integral of thousands of faces takes seconds and cannot be stopped: it runs apart, and a cancel does not wait for it
        TopoDS_Shape solid_shape = solid;
        double signed_volume = run_cancellable<double>("volume_integral", [solid_shape] {
            GProp_GProps v;
            volume_props(solid_shape, v);
            return v.Mass();
        });
        if (signed_volume < 0) solid.Reverse();
        return wrap(solid);
    });
}


/// A solid from faces that lie on analytic surfaces (a plane, cylinder, cone, sphere or torus) and are bounded by edges that are lines, circles or ellipses
/// between shared points: the faces of a mesh that was recognised as technical (a hole is a cylinder, a round is a cylinder or a torus). Every edge is made
/// once and shared by the two faces that have it, so they close without sewing; the pcurves are computed by the shape healing.
/// Surface parameters (12 numbers each): plane: origin, normal; cylinder: origin, axis, radius; cone: origin, axis, semi-angle, radius at the origin;
/// sphere: centre, axis, radius; torus: centre, axis, major radius, minor radius. Edge parameters (12 each): circle: centre, normal, xdir, radius (the arc
/// runs counter-clockwise about the normal from the first to the second point); ellipse: centre, normal, xdir, major, minor.
// The faces of the last `solid_from_surfaces` of this thread that did not come out as the mesh says (the area is more than a tenth off, or the face could not be made): the person of
// the conversion takes them out of the round faces and tries again, so a face that does not work costs that face, not the whole conversion.
static thread_local std::vector<uint32_t> g_surface_problems;
rust::Vec<uint32_t> surface_problems() {
    rust::Vec<uint32_t> v;
    for (uint32_t x : g_surface_problems) v.push_back(x);
    return v;
}

std::shared_ptr<Shape> solid_from_surfaces(rust::Slice<const double> pts, rust::Slice<const double> point_tol, rust::Slice<const uint32_t> surf_kind,
                                           rust::Slice<const double> surf_params, rust::Slice<const uint32_t> edge_kind, rust::Slice<const uint32_t> edge_v,
                                           rust::Slice<const double> edge_params, rust::Slice<const double> edge_tol, rust::Slice<const uint32_t> loop_edges,
                                           rust::Slice<const uint32_t> loop_offsets, rust::Slice<const uint32_t> face_offsets,
                                           rust::Slice<const uint32_t> face_surf, rust::Slice<const double> face_area, double tol) {
    return guarded("solid_from_surfaces", [&] {
        g_surface_problems.clear();
        const size_t np = pts.size() / 3;
        BRep_Builder bb;
        std::vector<TopoDS_Vertex> verts(np);
        std::vector<bool> made(np, false);
        auto ptol = [&](uint32_t i) { return point_tol.size() > i ? std::max(point_tol[i], tol) : tol; };
        auto pnt = [&](uint32_t i) { return gp_Pnt(pts[3 * i], pts[3 * i + 1], pts[3 * i + 2]); };
        auto vertex = [&](uint32_t i) -> TopoDS_Vertex {
            if (!made[i]) {
                bb.MakeVertex(verts[i], pnt(i), ptol(i));
                made[i] = true;
            }
            return verts[i];
        };
        const size_t ne = edge_kind.size();
        std::vector<TopoDS_Edge> edges(ne);
        for (size_t e = 0; e < ne; ++e) {
            const uint32_t a = edge_v[2 * e], b = edge_v[2 * e + 1];
            const double* p = &edge_params[12 * e];
            const double etol = std::max(edge_tol.size() > e ? edge_tol[e] : 0.0, tol);
            if (edge_kind[e] == 0) {
                BRepBuilderAPI_MakeEdge me(vertex(a), vertex(b));
                if (!me.IsDone()) fail("two points of a face are the same point (edge " + std::to_string(e) + ")");
                edges[e] = me.Edge();
            } else {
                Handle(Geom_Curve) curve;
                double p0 = 0, p1 = 0;
                const gp_Pnt c(p[0], p[1], p[2]);
                const gp_Dir n(p[3], p[4], p[5]);
                const gp_Dir x(p[6], p[7], p[8]);
                if (edge_kind[e] == 1) {
                    gp_Circ circ(gp_Ax2(c, n, x), p[9]);
                    curve = new Geom_Circle(circ);
                    p0 = ElCLib::Parameter(circ, pnt(a));
                    p1 = ElCLib::Parameter(circ, pnt(b));
                } else {
                    gp_Elips el(gp_Ax2(c, n, x), p[9], p[10]);
                    curve = new Geom_Ellipse(el);
                    p0 = ElCLib::Parameter(el, pnt(a));
                    p1 = ElCLib::Parameter(el, pnt(b));
                }
                if (a == b) p1 = p0 + 2.0 * M_PI;
                else if (p1 <= p0) p1 += 2.0 * M_PI;
                // the points must lie on the curve within the tolerance of the vertex (before the edge is made: it refuses a vertex that is farther)
                {
                    gp_Pnt qa = curve->Value(p0), qb = curve->Value(p1);
                    bb.UpdateVertex(vertex(a), std::max(ptol(a), qa.Distance(pnt(a)) * 1.01 + 1e-7));
                    bb.UpdateVertex(vertex(b), std::max(ptol(b), qb.Distance(pnt(b)) * 1.01 + 1e-7));
                }
                BRepBuilderAPI_MakeEdge me(curve, vertex(a), vertex(b), p0, p1);
                if (!me.IsDone()) fail("an arc of a face could not be made (edge " + std::to_string(e) + ", kind " + std::to_string(edge_kind[e]) + ", error " + std::to_string((int)me.Error()) + ", parameters " + std::to_string(p0) + " " + std::to_string(p1) + ", radius " + std::to_string(p[9]) + ")");
                edges[e] = me.Edge();
            }
            bb.UpdateEdge(edges[e], etol);
            bb.UpdateVertex(vertex(a), etol);
            bb.UpdateVertex(vertex(b), etol);
        }
        const size_t ns = surf_kind.size();
        std::vector<Handle(Geom_Surface)> surfs(ns);
        for (size_t s = 0; s < ns; ++s) {
            const double* p = &surf_params[12 * s];
            const gp_Pnt o(p[0], p[1], p[2]);
            const gp_Dir ax(p[3], p[4], p[5]);
            switch (surf_kind[s]) {
                case 0: surfs[s] = new Geom_Plane(gp_Pln(o, ax)); break;
                case 1: surfs[s] = new Geom_CylindricalSurface(gp_Ax3(o, ax), p[6]); break;
                case 2: surfs[s] = new Geom_ConicalSurface(gp_Ax3(o, ax), p[6], p[7]); break;
                case 3: surfs[s] = new Geom_SphericalSurface(gp_Ax3(o, ax), p[6]); break;
                case 4: surfs[s] = new Geom_ToroidalSurface(gp_Ax3(o, ax), p[6], p[7]); break;
                default: fail("unknown surface kind");
            }
        }
        // put together edge by edge, without the connection checks of BRepBuilderAPI_MakeWire (which replaces an edge by a copy when two different points lie
        // within each other's tolerance, and then the neighbouring face no longer shares the edge)
        auto wire_of = [&](size_t l) -> TopoDS_Wire {
            TopoDS_Wire w;
            bb.MakeWire(w);
            for (uint32_t k = loop_offsets[l]; k < loop_offsets[l + 1]; ++k) {
                const uint32_t code = loop_edges[k];
                TopoDS_Edge e = edges[code >> 1];
                if (code & 1) e.Reverse();
                bb.Add(w, e);
            }
            w.Closed(Standard_True);
            return w;
        };
        double sew_tol = std::max(tol, 1e-6);
        for (double t : edge_tol) sew_tol = std::max(sew_tol, 2.0 * t);
        for (double t : point_tol) sew_tol = std::max(sew_tol, 1.5 * t);
        sew_tol = std::min(sew_tol, 0.05);
        BRepBuilderAPI_Sewing sew(sew_tol);
        sew.SetNonManifoldMode(Standard_False);
        size_t added = 0;
        const size_t nf = face_offsets.size() - 1;
        for (size_t f = 0; f < nf; ++f) {
            if ((f & 15) == 0) check_cancelled();
            if (face_offsets[f] == face_offsets[f + 1]) continue;
            const uint32_t l0 = face_offsets[f], l1 = face_offsets[f + 1];
            // the face is made with the loops in the given order and, when it has several, reversed: on a periodic surface the shape healing may put the
            // second loop a period away, and the face that comes out then has the wrong area (the mesh says what it should be)
            TopoDS_Face best;
            double best_err = 1e300;
            for (int attempt = 0; attempt < (l1 - l0 > 1 ? 2 : 1); ++attempt) {
                TopoDS_Face face;
                try {
                    auto loop_at = [&](uint32_t k) { return attempt == 0 ? l0 + k : l1 - 1 - k; };
                    if (surf_kind[face_surf[f]] == 4 && l1 - l0 == 2) {
                        // a ring of a torus (a round along a circular edge): the shape healing cannot tell on which side of the tube the second circle is, so the
                        // face is made between the two circles, on the side that has the area of the mesh, and sewn to its neighbours
                        Handle(Geom_Surface) sf = surfs[face_surf[f]];
                        ShapeAnalysis_Surface sas(sf);
                        double vs[2];
                        for (int k = 0; k < 2; ++k) {
                            const uint32_t code = loop_edges[loop_offsets[l0 + k]];
                            const uint32_t e = code >> 1;
                            gp_Pnt2d uv = sas.ValueOfUV(pnt(edge_v[2 * e]), 1e-3);
                            vs[k] = uv.Y();
                        }
                        const double want = face_area.size() > f ? face_area[f] : 0.0;
                        double lo = std::min(vs[0], vs[1]), hi = std::max(vs[0], vs[1]);
                        TopoDS_Face pick;
                        double pick_err = 1e300;
                        for (int side = 0; side < 2; ++side) {
                            const double a = side == 0 ? lo : hi, b = side == 0 ? hi : lo + 2.0 * M_PI;
                            BRepBuilderAPI_MakeFace mf(sf, 0.0, 2.0 * M_PI, a, b, tol);
                            if (!mf.IsDone()) continue;
                            GProp_GProps fp;
                            BRepGProp::SurfaceProperties(mf.Face(), fp);
                            const double err = want > 0 ? std::abs(fp.Mass() - want) / want : (side == 0 ? 0.0 : 1.0);
                            if (err < pick_err) {
                                pick_err = err;
                                pick = mf.Face();
                            }
                        }
                        if (pick.IsNull()) fail("the ring of a torus could not be made");
                        face = pick;
                    } else if (surf_kind[face_surf[f]] == 0) {
                        BRepBuilderAPI_MakeFace mf(Handle(Geom_Plane)::DownCast(surfs[face_surf[f]])->Pln(), wire_of(loop_at(0)), Standard_True);
                        if (!mf.IsDone()) fail("a flat face could not be made (face " + std::to_string(f) + ")");
                        for (uint32_t k = 1; k < l1 - l0; ++k) mf.Add(wire_of(loop_at(k)));
                        face = mf.Face();
                    } else {
                        bb.MakeFace(face, surfs[face_surf[f]], TopLoc_Location(), tol);
                        ShapeFix_Edge sfe;
                        for (uint32_t k = 0; k < l1 - l0; ++k) {
                            TopoDS_Wire w = wire_of(loop_at(k));
                            for (TopExp_Explorer ex(w, TopAbs_EDGE); ex.More(); ex.Next()) sfe.FixAddPCurve(TopoDS::Edge(ex.Current()), face, Standard_False, tol);
                            bb.Add(face, w);
                        }
                    }
                    if (!(surf_kind[face_surf[f]] == 4 && l1 - l0 == 2)) {
                        ShapeFix_Face fix(face);
                        fix.FixOrientation();
                        fix.Perform();
                        face = fix.Face();
                    }
                } catch (...) {
                    if (attempt == 0 && l1 - l0 == 1) throw;
                    continue;
                }
                GProp_GProps fp;
                BRepGProp::SurfaceProperties(face, fp);
                const double want = face_area.size() > f ? face_area[f] : 0.0;
                const double err = want > 0 ? std::abs(std::abs(fp.Mass()) - want) / want : 0.0;
                if (std::getenv("ROLIDIUM_DEBUG_SURFACES")) std::fprintf(stderr, "face %zu kind %u r %g loops %u attempt %d area %g want %g%s\n", f, surf_kind[face_surf[f]], surf_params[12 * face_surf[f] + 6], l1 - l0, attempt, fp.Mass(), want, want > 0 && std::abs(std::abs(fp.Mass()) - want) / want > 0.1 ? " BAD" : "");
                if (std::getenv("ROLIDIUM_DEBUG_SURFACES") && want > 0 && err > 0.1) {
                    for (uint32_t k = l0; k < l1; ++k) {
                        std::fprintf(stderr, "   loop %u:", k - l0);
                        for (uint32_t q = loop_offsets[k]; q < loop_offsets[k + 1]; ++q) {
                            const uint32_t code = loop_edges[q]; const uint32_t e = code >> 1;
                            const double* ep = &edge_params[12 * e];
                            { const uint32_t va = (code & 1) ? edge_v[2 * e + 1] : edge_v[2 * e], vb = (code & 1) ? edge_v[2 * e] : edge_v[2 * e + 1];
                              std::fprintf(stderr, "[%u(%.3f %.3f %.3f)->%u(%.3f %.3f %.3f)]", va, pts[3*va], pts[3*va+1], pts[3*va+2], vb, pts[3*vb], pts[3*vb+1], pts[3*vb+2]); }
                            if (surf_kind[face_surf[f]] == 0 && edge_kind[e] != 0) {
                                const double* sp = &surf_params[12 * face_surf[f]];
                                const double dn = ep[3] * sp[3] + ep[4] * sp[4] + ep[5] * sp[5];
                                const double off = (ep[0] - sp[0]) * sp[3] + (ep[1] - sp[1]) * sp[4] + (ep[2] - sp[2]) * sp[5];
                                std::fprintf(stderr, "{normals dot %.4f, centre off the plane by %.4f}", dn, off);
                            }
                            if (edge_kind[e] == 0) std::fprintf(stderr, " L%u%s", e, (code & 1) ? "r" : "");
                            else {
                                const gp_Pnt c(ep[0], ep[1], ep[2]); const gp_Dir n(ep[3], ep[4], ep[5]); const gp_Dir x(ep[6], ep[7], ep[8]);
                                gp_Circ circ(gp_Ax2(c, n, x), ep[9]);
                                double a0 = ElCLib::Parameter(circ, pnt(edge_v[2 * e])), a1 = ElCLib::Parameter(circ, pnt(edge_v[2 * e + 1]));
                                if (edge_v[2 * e] == edge_v[2 * e + 1]) a1 = a0 + 2 * M_PI; else if (a1 <= a0) a1 += 2 * M_PI;
                                std::fprintf(stderr, " C%u%s(r%.3g sweep %.1fdeg)", e, (code & 1) ? "r" : "", ep[9], (a1 - a0) * 180 / M_PI);
                            }
                        }
                        std::fprintf(stderr, "\n");
                    }
                }
                if (std::getenv("ROLIDIUM_DEBUG_SURFACES") && want > 0 && err > 0.1 && surf_kind[face_surf[f]] == 0 && l1 - l0 == 1) {
                    // the area of the loop as a polygon, the arcs walked as the edge says (a) and the other way round (b)
                    const double* sp = &surf_params[12 * face_surf[f]];
                    gp_Vec nn(sp[3], sp[4], sp[5]);
                    for (int variant = 0; variant < 2; ++variant) {
                        std::vector<gp_Pnt> poly;
                        for (uint32_t q = loop_offsets[l0]; q < loop_offsets[l0 + 1]; ++q) {
                            const uint32_t code = loop_edges[q]; const uint32_t e = code >> 1;
                            std::vector<gp_Pnt> seg;
                            if (edge_kind[e] == 0) { seg.push_back(pnt(edge_v[2*e])); seg.push_back(pnt(edge_v[2*e+1])); }
                            else if (edge_kind[e] == 1) {
                                const double* ep = &edge_params[12 * e];
                                gp_Circ circ(gp_Ax2(gp_Pnt(ep[0], ep[1], ep[2]), gp_Dir(ep[3], ep[4], ep[5]), gp_Dir(ep[6], ep[7], ep[8])), ep[9]);
                                double a0 = ElCLib::Parameter(circ, pnt(edge_v[2*e])), a1 = ElCLib::Parameter(circ, pnt(edge_v[2*e+1]));
                                if (a1 <= a0) a1 += 2 * M_PI;
                                if (variant == 1) a1 -= 2 * M_PI;
                                for (int i = 0; i <= 64; ++i) seg.push_back(ElCLib::Value(a0 + (a1 - a0) * i / 64.0, circ));
                            } else { seg.push_back(pnt(edge_v[2*e])); seg.push_back(pnt(edge_v[2*e+1])); }
                            if (code & 1) std::reverse(seg.begin(), seg.end());
                            for (auto& g : seg) poly.push_back(g);
                        }
                        gp_Vec sum(0, 0, 0);
                        for (size_t i = 0; i < poly.size(); ++i) { gp_Vec a(gp_Pnt(0,0,0), poly[i]), b(gp_Pnt(0,0,0), poly[(i + 1) % poly.size()]); sum += a.Crossed(b); }
                        std::fprintf(stderr, "   polygon area variant %d: %g\n", variant, std::abs(sum.Dot(nn)) / 2.0);
                    }
                }
                if (err < best_err) {
                    best_err = err;
                    best = face;
                }
                if (err < 0.25) break;
            }
            if (best.IsNull()) {
                g_surface_problems.push_back((uint32_t)f);
                fail("a face could not be made (face " + std::to_string(f) + ")");
            }
            if (best_err > 0.1) g_surface_problems.push_back((uint32_t)f);
            sew.Add(best);
            ++added;
        }
        if (added == 0) fail("there are no faces");
        sew.Perform(progress());
        check_cancelled();
        if (std::getenv("ROLIDIUM_DEBUG_SURFACES")) std::fprintf(stderr, "sewing: free %d multiple %d degenerated %d\n", sew.NbFreeEdges(), sew.NbMultipleEdges(), sew.NbDegeneratedShapes());
        // faces that were not sewn into a closed shell do not become a solid whatever is done to them afterwards; saying so now saves the healing and the checks
        if (sew.NbFreeEdges() > 0) fail("the faces could not be sewn together (" + std::to_string(sew.NbFreeEdges()) + " edges stay open)");
        TopoDS_Shape sewn = sew.SewedShape();
        TopoDS_Shell shell;
        for (TopExp_Explorer ex(sewn, TopAbs_SHELL); ex.More(); ex.Next()) { shell = TopoDS::Shell(ex.Current()); break; }
        if (shell.IsNull()) fail("the faces could not be sewn into a shell");
        ShapeFix_Shell fs(shell);
        fs.FixFaceOrientation(shell);
        fs.Perform(progress());
        check_cancelled();
        TopoDS_Shell fixed = fs.Shell();
        check_cancelled();
        ShapeFix_Solid fsol;
        TopoDS_Solid solid = fsol.SolidFromShell(fixed);
        TopoDS_Shape solid_shape = solid;
        double signed_volume = run_cancellable<double>("volume_integral", [solid_shape] {
            GProp_GProps v;
            volume_props(solid_shape, v);
            return v.Mass();
        });
        if (signed_volume < 0) solid.Reverse();
        if (std::getenv("ROLIDIUM_DEBUG_SURFACES")) {
            BRepCheck_Analyzer an(solid);
            std::fprintf(stderr, "shell closed %d solid valid %d volume %g\n", (int)BRep_Tool::IsClosed(fixed), (int)an.IsValid(), signed_volume);
            for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
                BRepCheck_Analyzer fa(ex.Current());
                std::fprintf(stderr, " face valid %d\n", (int)fa.IsValid());
            }
            TopTools_IndexedDataMapOfShapeListOfShape em;
            TopExp::MapShapesAndAncestors(fixed, TopAbs_EDGE, TopAbs_FACE, em);
            for (int i = 1; i <= em.Extent(); ++i) {
                const TopoDS_Edge& e = TopoDS::Edge(em.FindKey(i));
                BRepAdaptor_Curve ca(e);
                std::fprintf(stderr, " edge %d faces %d type %d degen %d first %g last %g tol %g\n", i, em.FindFromIndex(i).Extent(), (int)ca.GetType(), (int)BRep_Tool::Degenerated(e), ca.FirstParameter(), ca.LastParameter(), BRep_Tool::Tolerance(e));
            }
        }
        return wrap(solid);
    });
}

uint32_t solid_count(const Shape& s) {
    uint32_t n = 0;
    for (TopExp_Explorer ex(s.s, TopAbs_SOLID); ex.More(); ex.Next()) ++n;
    return n;
}
bool point_in_solid(const Shape& sh, std::array<double, 3> p) {
    return guarded("point_in_solid", [&] {
        BRepClass3d_SolidClassifier cl(sh.s, gp_Pnt(p[0], p[1], p[2]), 1e-6);
        return cl.State() == TopAbs_IN;
    });
}

bool point_outside(const Shape& sh, std::array<double, 3> p) {
    return guarded("point_outside", [&] {
        BRepClass3d_SolidClassifier cl(sh.s, gp_Pnt(p[0], p[1], p[2]), 1e-6);
        return cl.State() == TopAbs_OUT;
    });
}

// the shape with the tolerances of its edges and vertices limited to `limit` (a copy): a merge with a fuzzy value leaves them as large as the gap that it closed. An empty answer (an error) when the shape is not valid with them limited.
std::shared_ptr<Shape> limit_tolerance(const Shape& sh, double limit) {
    return guarded("limit_tolerance", [&] {
        BRepBuilderAPI_Copy cp(sh.s);
        TopoDS_Shape c = cp.Shape();
        ShapeFix_ShapeTolerance fix;
        fix.LimitTolerance(c, 1e-7, limit);
        PoolUse pool;
        BRepCheck_Analyzer an(c, /*GeomControls=*/false, /*isParallel=*/true);
        if (!an.IsValid()) fail("the shape is not valid with small tolerances");
        return wrap(c);
    });
}

// the largest tolerance of an edge or a vertex of the shape (mm): a boolean operation with a fuzzy value raises them, and an edge with a large tolerance is not a good base for a round
double max_tolerance(const Shape& sh) {
    return guarded("max_tolerance", [&] {
        double m = 0.0;
        for (TopExp_Explorer ex(sh.s, TopAbs_EDGE); ex.More(); ex.Next()) m = std::max(m, BRep_Tool::Tolerance(TopoDS::Edge(ex.Current())));
        for (TopExp_Explorer ex(sh.s, TopAbs_VERTEX); ex.More(); ex.Next()) m = std::max(m, BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
        return m;
    });
}

// The tolerance of every edge (in the order of the edges of the shape) and of every vertex after them: where a shape carries large tolerances (R3-3).
rust::Vec<double> edge_tolerances(const Shape& sh) {
    return guarded("edge_tolerances", [&] {
        rust::Vec<double> out;
        for (int i = 1; i <= sh.edges.Extent(); ++i) out.push_back(BRep_Tool::Tolerance(TopoDS::Edge(sh.edges.FindKey(i))));
        return out;
    });
}

std::shared_ptr<Shape> solid_at(const Shape& s, uint32_t index) {
    return guarded("solid_at", [&] {
        uint32_t i = 0;
        for (TopExp_Explorer ex(s.s, TopAbs_SOLID); ex.More(); ex.Next(), ++i) {
            if (i == index) return wrap(ex.Current());
        }
        fail("solid index out of range");
    });
}

uint32_t face_count(const Shape& s) noexcept { return (uint32_t)s.faces.Extent(); }
uint32_t edge_count(const Shape& s) noexcept { return (uint32_t)s.edges.Extent(); }

FaceInfo face_info(const Shape& sh, uint32_t index) {
    return guarded("face_info", [&] {
        const TopoDS_Face& f = face_at(sh, index);
        BRepAdaptor_Surface sf(f);
        FaceInfo fi{};
        GProp_GProps gp;
        BRepGProp::SurfaceProperties(f, gp);
        fi.area = gp.Mass();
        int inner = 0;
        TopoDS_Wire outer = BRepTools::OuterWire(f);
        for (TopExp_Explorer ex(f, TopAbs_WIRE); ex.More(); ex.Next())
            if (!ex.Current().IsSame(outer)) ++inner;
        fi.inner_wires = (uint32_t)inner;
        bool rev = f.Orientation() == TopAbs_REVERSED;
        switch (sf.GetType()) {
            case GeomAbs_Plane: {
                fi.kind = 0;
                gp_Pln p = sf.Plane();
                // The natural normal of the surface is X x Y of its placement; for a plane with a left-handed placement
                // (some blends make them) that is the opposite of Axis().Direction().
                gp_Dir n = p.Position().XDirection().Crossed(p.Position().YDirection());
                if (rev) n.Reverse();
                fi.nx = n.X(); fi.ny = n.Y(); fi.nz = n.Z();
                gp_Pnt o = p.Location();
                fi.ox = o.X(); fi.oy = o.Y(); fi.oz = o.Z();
                break;
            }
            case GeomAbs_Cylinder: {
                fi.kind = 1;
                gp_Cylinder c = sf.Cylinder();
                gp_Dir d = c.Axis().Direction();
                fi.nx = d.X(); fi.ny = d.Y(); fi.nz = d.Z();
                gp_Pnt o = c.Location();
                fi.ox = o.X(); fi.oy = o.Y(); fi.oz = o.Z();
                fi.radius = c.Radius();
                break;
            }
            case GeomAbs_Cone: {
                fi.kind = 2;
                gp_Cone c = sf.Cone();
                gp_Dir d = c.Axis().Direction();
                fi.nx = d.X(); fi.ny = d.Y(); fi.nz = d.Z();
                gp_Pnt o = c.Location();
                fi.ox = o.X(); fi.oy = o.Y(); fi.oz = o.Z();
                fi.radius = c.RefRadius();
                break;
            }
            case GeomAbs_Sphere: {
                fi.kind = 3;
                gp_Sphere s = sf.Sphere();
                gp_Pnt o = s.Location();
                fi.ox = o.X(); fi.oy = o.Y(); fi.oz = o.Z();
                fi.radius = s.Radius();
                break;
            }
            case GeomAbs_Torus: {
                fi.kind = 4;
                gp_Torus t = sf.Torus();
                gp_Dir d = t.Axis().Direction();
                fi.nx = d.X(); fi.ny = d.Y(); fi.nz = d.Z();
                gp_Pnt o = t.Location();
                fi.ox = o.X(); fi.oy = o.Y(); fi.oz = o.Z();
                fi.radius = t.MajorRadius();
                break;
            }
            default: fi.kind = 5;
        }
        return fi;
    });
}

EdgeInfo edge_info(const Shape& sh, uint32_t index) {
    return guarded("edge_info", [&] {
        const TopoDS_Edge& e = edge_at(sh, index);
        BRepAdaptor_Curve c(e);
        EdgeInfo ei{};
        gp_Pnt a = c.Value(c.FirstParameter()), b = c.Value(c.LastParameter());
        ei.sx = a.X(); ei.sy = a.Y(); ei.sz = a.Z();
        ei.ex = b.X(); ei.ey = b.Y(); ei.ez = b.Z();
        GProp_GProps gp;
        BRepGProp::LinearProperties(e, gp);
        ei.length = gp.Mass();
        switch (c.GetType()) {
            case GeomAbs_Line: ei.kind = 0; break;
            case GeomAbs_Circle: ei.kind = 1; ei.radius = c.Circle().Radius(); break;
            default: ei.kind = 2;
        }
        return ei;
    });
}

rust::Vec<double> edge_distances(const Shape& sh, std::array<double, 3> point) {
    return guarded("edge_distances", [&] {
        const gp_Pnt p(point[0], point[1], point[2]);
        rust::Vec<double> out;
        for (int i = 1; i <= sh.edges.Extent(); ++i) {
            const TopoDS_Edge& e = TopoDS::Edge(sh.edges.FindKey(i));
            if (BRep_Tool::Degenerated(e)) {
                out.push_back(-1.0);
                continue;
            }
            BRepAdaptor_Curve c(e);
            double d = std::min(p.Distance(c.Value(c.FirstParameter())), p.Distance(c.Value(c.LastParameter())));
            Extrema_ExtPC x(p, c);
            if (x.IsDone())
                for (int k = 1; k <= x.NbExt(); ++k) d = std::min(d, std::sqrt(x.SquareDistance(k)));
            out.push_back(d);
        }
        return out;
    });
}

rust::Vec<double> edge_geom(const Shape& sh, uint32_t index) {
    return guarded("edge_geom", [&] {
        const TopoDS_Edge& e = edge_at(sh, index);
        BRepAdaptor_Curve c(e);
        rust::Vec<double> out;
        gp_Pnt m = c.Value(0.5 * (c.FirstParameter() + c.LastParameter()));
        out.push_back(m.X()); out.push_back(m.Y()); out.push_back(m.Z());
        if (c.GetType() == GeomAbs_Circle) {
            gp_Circ ci = c.Circle();
            gp_Pnt o = ci.Location();
            gp_Dir n = ci.Axis().Direction();
            out.push_back(o.X()); out.push_back(o.Y()); out.push_back(o.Z());
            out.push_back(n.X()); out.push_back(n.Y()); out.push_back(n.Z());
        } else {
            for (int i = 0; i < 6; ++i) out.push_back(0.0);
        }
        return out;
    });
}

// Start point, start tangent, end point, end tangent of an edge (tangents are unit vectors in the direction of the curve parameter).
rust::Vec<double> edge_ends(const Shape& sh, uint32_t index) {
    return guarded("edge_ends", [&] {
        const TopoDS_Edge& e = edge_at(sh, index);
        BRepAdaptor_Curve c(e);
        rust::Vec<double> out;
        for (double t : {c.FirstParameter(), c.LastParameter()}) {
            gp_Pnt p; gp_Vec d;
            c.D1(t, p, d);
            double len = d.Magnitude();
            if (len > 1e-12) d.Divide(len);
            out.push_back(p.X()); out.push_back(p.Y()); out.push_back(p.Z());
            out.push_back(d.X()); out.push_back(d.Y()); out.push_back(d.Z());
        }
        return out;
    });
}

// True when the faces of the shape cut through each other (a damaged result of a round or chamfer, for example).
bool has_self_intersections(const Shape& sh) {
    try {
        KernelLock lock;
        PoolUse pool;
        BOPAlgo_ArgumentAnalyzer an;
        an.SetShape1(sh.s);
        an.SetRunParallel(run_parallel());
        an.SelfInterMode() = true;
        an.SmallEdgeMode() = false;
        an.RebuildFaceMode() = false;
        an.TangentMode() = false;
        an.MergeVertexMode() = false;
        an.MergeEdgeMode() = false;
        an.ContinuityMode() = false;
        an.CurveOnSurfaceMode() = false;
        an.Perform();
        return an.HasFaulty();
    } catch (...) {
        return false;
    }
}

std::shared_ptr<Shape> face_shape(const Shape& sh, uint32_t index) {
    return guarded("face_shape", [&] { return wrap(face_at(sh, index)); });
}

void face_outline(const Shape& sh, uint32_t index, double deflection, rust::Vec<float>& pts, rust::Vec<uint32_t>& offs) {
    guarded("face_outline", [&] {
        const TopoDS_Face& f = face_at(sh, index);
        uint32_t n = 0;
        for (TopExp_Explorer ex(f, TopAbs_EDGE); ex.More(); ex.Next()) {
            BRepAdaptor_Curve c(TopoDS::Edge(ex.Current()));
            GCPnts_TangentialDeflection tg(c, 0.3, deflection);
            offs.push_back(n);
            for (int i = 1; i <= tg.NbPoints(); ++i) {
                gp_Pnt p = tg.Value(i);
                pts.push_back((float)p.X()); pts.push_back((float)p.Y()); pts.push_back((float)p.Z());
                ++n;
            }
        }
        offs.push_back(n);
        return 0;
    });
}

rust::Vec<uint32_t> face_edges(const Shape& sh, uint32_t index) {
    return guarded("face_edges", [&] {
        const TopoDS_Face& f = face_at(sh, index);
        rust::Vec<uint32_t> out;
        TopTools_IndexedMapOfShape m;
        TopExp::MapShapes(f, TopAbs_EDGE, m);
        for (int i = 1; i <= m.Extent(); ++i) {
            int idx = sh.edges.FindIndex(m.FindKey(i));
            if (idx > 0) out.push_back((uint32_t)(idx - 1));
        }
        return out;
    });
}

OpResult boolean_op(const Shape& a, const Shape& b, uint32_t op, bool unify) {
    return guarded("boolean", [&] {
        check_cancelled();
        std::unique_ptr<BRepAlgoAPI_BooleanOperation> alg;
        if (op == 0) alg.reset(new BRepAlgoAPI_Fuse());
        else if (op == 1) alg.reset(new BRepAlgoAPI_Cut());
        else if (op == 2) alg.reset(new BRepAlgoAPI_Common());
        else fail("unknown boolean operation");
        // A boolean operation makes the tolerances of the edges and vertices of its arguments larger, in the shapes themselves (the bodies of the document share
        // them), with a fuzzy value or glue and also without them: it works on copies, so that the bodies that stay in the document are as they were (copied)
        auto [ca, cb] = copied_pair(a.s, b.s);
        auto copy_a = std::make_shared<Shape>(ca);
        auto copy_b = std::make_shared<Shape>(cb);
        const Shape& arg_a = *copy_a;
        const Shape& arg_b = *copy_b;
        TopTools_ListOfShape args, tools;
        args.Append(arg_a.s);
        tools.Append(arg_b.s);
        alg->SetArguments(args);
        alg->SetTools(tools);
        alg->SetRunParallel(run_parallel());
        PoolUse pool;
        if (t_fuzzy > 0.0) alg->SetFuzzyValue(t_fuzzy);
        if (t_glue == 1) alg->SetGlue(BOPAlgo_GlueShift);
        else if (t_glue == 2) alg->SetGlue(BOPAlgo_GlueFull);
        {
            StageTimer st("boolean");
            alg->Build(progress());
        }
        check_cancelled();
        if (!alg->IsDone() || alg->HasErrors()) fail("boolean operation failed");
        TopoDS_Shape res = alg->Shape();
        if (res.IsNull()) fail("boolean produced an empty result");
        Handle(BRepTools_History) hist = alg->History();
        if (unify) {
            ShapeUpgrade_UnifySameDomain usd(res, true, true, false);
            usd.SetLinearTolerance(1e-6);
            usd.SetAngularTolerance(1e-6);
            {
                StageTimer st("unify same domain");
                usd.Build();
            }
            res = usd.Shape();
            if (!hist.IsNull()) hist->Merge(usd.History());
            else hist = usd.History();
        }
        return make_result(first_solid(res), hist, &arg_a, &arg_b);
    });
}

OpResult unify_same_domain(const Shape& sh) {
    return guarded("unify_same_domain", [&] {
        check_cancelled();
        ShapeUpgrade_UnifySameDomain usd(sh.s, true, true, false);
        usd.Build();
        return make_result(usd.Shape(), usd.History(), &sh, nullptr);
    });
}

OpResult fillet_edges(const Shape& sh, rust::Slice<const uint32_t> edges, double radius) {
    return guarded("fillet", [&] {
        check_cancelled();
        if (!(radius > 0)) fail("fillet radius must be positive");
        BRepFilletAPI_MakeFillet mk(sh.s);
        for (uint32_t e : edges) mk.Add(radius, edge_at(sh, e));
        mk.Build(progress());
        check_cancelled();
        if (!mk.IsDone()) fail("fillet failed (radius too large for the selected edges?)");
        TopoDS_Shape res = mk.Shape();
        Handle(BRepTools_History) none;
        // Fillet history: modified faces via MakeFillet::Modified.
        OpResult r;
        r.shape = wrap(res);
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            bool any = false;
            if (mk.IsDeleted(f)) continue;
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            if (!any) {
                int idx = r.shape->faces.FindIndex(f);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

OpResult fillet_edges_radii(const Shape& sh, rust::Slice<const uint32_t> edges, rust::Slice<const double> radii) {
    return guarded("fillet", [&] {
        check_cancelled();
        if (edges.size() != radii.size() || edges.size() == 0) fail("fillet needs one radius per edge");
        BRepFilletAPI_MakeFillet mk(sh.s);
        for (size_t i = 0; i < edges.size(); ++i) {
            if (!(radii[i] > 0)) fail("fillet radius must be positive");
            if (mk.Contour(edge_at(sh, edges[i])) == 0) mk.Add(radii[i], edge_at(sh, edges[i]));
        }
        for (size_t i = 0; i < edges.size(); ++i) {
            const TopoDS_Edge& e = edge_at(sh, edges[i]);
            mk.SetRadius(radii[i], mk.Contour(e), e);
        }
        mk.Build(progress());
        check_cancelled();
        if (!mk.IsDone()) fail("fillet failed (radius too large for the selected edges?)");
        OpResult r;
        r.shape = wrap(mk.Shape());
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            if (mk.IsDeleted(f)) continue;
            bool any = false;
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            if (!any) {
                int idx = r.shape->faces.FindIndex(f);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }

        for (size_t i = 0; i < edges.size(); ++i) {
            for (const TopoDS_Shape& g : mk.Generated(edge_at(sh, edges[i]))) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(2); r.history.push_back(edges[i]); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

OpResult chamfer_edges_asym(const Shape& sh, rust::Slice<const uint32_t> edges, rust::Slice<const uint32_t> faces,
                            rust::Slice<const double> d1, rust::Slice<const double> d2) {
    return guarded("chamfer", [&] {
        check_cancelled();
        if (edges.size() != faces.size() || edges.size() == 0) fail("chamfer needs a reference face per edge");
        if (d1.size() != edges.size() || d2.size() != edges.size()) fail("chamfer needs two distances per edge");
        BRepFilletAPI_MakeChamfer mk(sh.s);
        for (size_t i = 0; i < edges.size(); ++i) {
            if (!(d1[i] > 0) || !(d2[i] > 0)) fail("chamfer distances must be positive");
            mk.Add(d1[i], d2[i], edge_at(sh, edges[i]), face_at(sh, faces[i]));
        }
        mk.Build(progress());
        check_cancelled();
        if (!mk.IsDone()) fail("chamfer failed (distance too large for the selected edges?)");
        OpResult r;
        r.shape = wrap(mk.Shape());
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            if (mk.IsDeleted(f)) continue;
            bool any = false;
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            if (!any) {
                int idx = r.shape->faces.FindIndex(f);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        for (uint32_t e : edges) {
            for (const TopoDS_Shape& g : mk.Generated(edge_at(sh, e))) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(2); r.history.push_back(e); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

OpResult chamfer_edges(const Shape& sh, rust::Slice<const uint32_t> edges, double distance) {
    return guarded("chamfer", [&] {
        check_cancelled();
        if (!(distance > 0)) fail("chamfer distance must be positive");
        BRepFilletAPI_MakeChamfer mk(sh.s);
        for (uint32_t e : edges) mk.Add(distance, edge_at(sh, e));
        mk.Build(progress());
        check_cancelled();
        if (!mk.IsDone()) fail("chamfer failed (distance too large for the selected edges?)");
        OpResult r;
        r.shape = wrap(mk.Shape());
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            if (mk.IsDeleted(f)) continue;
            bool any = false;
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            if (!any) {
                int idx = r.shape->faces.FindIndex(f);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        for (uint32_t e : edges) {
            for (const TopoDS_Shape& g : mk.Generated(edge_at(sh, e))) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(2); r.history.push_back(e); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

OpResult defeature_faces(const Shape& sh, rust::Slice<const uint32_t> faces) {
    return guarded("defeature", [&] {
        check_cancelled();
        // D177: the removal of faces extends their neighbours and trims them with a boolean operation of its own that does not look at the cancel flag; beside the faces
        // of a thread it ran for minutes and Cancel waited for it. It runs on a copy of the body (nothing it writes is shared) on a thread of its own: a cancel returns at
        // once, and the thread stops at its next check or ends by itself, its answer thrown away.
        BRepBuilderAPI_Copy cp(sh.s, Standard_True, Standard_False);
        auto copy = std::make_shared<Shape>(cp.Shape());
        std::vector<uint32_t> orig_of(copy->faces.Extent(), UINT32_MAX);
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            int j = copy->faces.FindIndex(cp.ModifiedShape(sh.faces.FindKey(i)));
            if (j > 0) orig_of[j - 1] = (uint32_t)(i - 1);
        }
        std::vector<TopoDS_Shape> remove;
        for (uint32_t f : faces) remove.push_back(cp.ModifiedShape(face_at(sh, f)));
        OpResult r = run_cancellable<OpResult>("defeature", [copy, remove]() {
            Handle(AbandonIndicator) ind = new AbandonIndicator();
            ind->flag = t_abandoned;
            BRepAlgoAPI_Defeaturing df;
            df.SetShape(copy->s);
            for (const TopoDS_Shape& f : remove) df.AddFaceToRemove(f);
            df.SetToFillHistory(true);
            df.Build(ind->Start());
            check_abandoned();
            if (!df.IsDone() || df.HasErrors()) fail("the faces cannot be removed (the neighbouring faces cannot be extended to close the gap)");
            TopoDS_Shape res = df.Shape();
            if (res.IsNull()) fail("removing the faces produced an empty result");
            return make_result(first_solid(res), df.History(), copy.get(), nullptr);
        });
        // the history names the faces of the copy: back to those of the body
        for (size_t k = 0; k + 2 < r.history.size(); k += 3) {
            if (r.history[k] == 0 && r.history[k + 1] < orig_of.size()) r.history[k + 1] = orig_of[r.history[k + 1]];
        }
        return r;
    });
}


// A hollow solid: the faces in `faces` are taken away (the openings) and the walls get the thickness `thickness` (negative: inwards, positive: outwards).
// Without a face to take away the solid is closed and hollow: the outer solid minus the same solid offset inwards. `arcs`: round the corners
// that stick out (otherwise they are mitred).
// While it lives, the algorithms of the kernel that are started inside another algorithm (the meetings of the moved faces inside an offset) may use several threads: the offset has
// no switch of its own for them, and on one thread the shell of a body of 153 freeform faces spent ten minutes there.
struct InnerParallel {
    PoolUse pool;
    bool before;
    InnerParallel() : before(BOPAlgo_Options::GetParallelMode()) { BOPAlgo_Options::SetParallelMode(run_parallel()); }
    ~InnerParallel() { BOPAlgo_Options::SetParallelMode(before); }
};

OpResult shell_solid(const Shape& sh, rust::Slice<const uint32_t> faces, double thickness, bool arcs) {
    return guarded("shell", [&] {
        check_cancelled();
        InnerParallel inner_parallel;
        if (!(std::abs(thickness) > 1e-6)) fail("the wall thickness must not be zero");
        GeomAbs_JoinType jt = arcs ? GeomAbs_Arc : GeomAbs_Intersection;
        OpResult r;
        if (faces.size() == 0) {
            // closed: the cavity is the solid offset inwards
            const double signed_offset = -std::abs(thickness) * (thickness < 0 ? 1.0 : -1.0);
            auto one_shell = [](const TopoDS_Shape& s, TopoDS_Shell& out) {
                int n = 0;
                for (TopExp_Explorer ex(s, TopAbs_SHELL); ex.More(); ex.Next()) { out = TopoDS::Shell(ex.Current()); n++; }
                return n == 1;
            };
            // The hollow body is the outer shell with the inner shell as its cavity: put together from the two shells. (It was the outer solid minus the inner one: on a body of many
            // freeform faces the two surfaces lie a wall apart everywhere, and the subtraction looked at every pair of an edge and a face for minutes to find that nothing meets.)
            auto from_two_shells = [&](const TopoDS_Shape& cavity, OpResult& out) {
                const TopoDS_Shape& outside = thickness < 0 ? sh.s : cavity;
                const TopoDS_Shape& inside = thickness < 0 ? cavity : sh.s;
                TopoDS_Shell so, si;
                if (!one_shell(outside, so) || !one_shell(inside, si)) return false;
                StageTimer st("shell: the solid of the two shells");
                // the inside lies in the outside: corners of the inner shell (two dozen, spread over it) are inside the outer solid, at least half a wall from its surface
                TopTools_IndexedMapOfShape vs;
                TopExp::MapShapes(si, TopAbs_VERTEX, vs);
                if (vs.Extent() == 0) return false;
                BRepClass3d_SolidClassifier cls(outside);
                const int step = std::max(1, vs.Extent() / 24);
                for (int i = 1; i <= vs.Extent(); i += step) {
                    gp_Pnt q = BRep_Tool::Pnt(TopoDS::Vertex(vs(i)));
                    cls.Perform(q, 1e-7);
                    if (cls.State() != TopAbs_IN) return false;
                    BRepExtrema_DistShapeShape gap(BRepBuilderAPI_MakeVertex(q).Vertex(), so);
                    if (!gap.IsDone() || gap.Value() < 0.5 * std::abs(thickness)) return false;
                }
                check_cancelled();
                TopoDS_Shape cav = si.Reversed();
                BRepBuilderAPI_MakeSolid ms(so, TopoDS::Shell(cav));
                if (!ms.IsDone()) return false;
                TopoDS_Solid hollow = ms.Solid();
                PoolUse pool;
                BRepCheck_Analyzer an(hollow, /*GeomControls=*/false, /*isParallel=*/true);
                GProp_GProps whole, full;
                volume_props(hollow, whole);
                volume_props(outside, full);
                // a body with a cavity: valid, and smaller than the full body
                if (!an.IsValid() || !(whole.Mass() > 0) || !(whole.Mass() < full.Mass())) return false;
                out.shape = wrap(hollow);
                for (int i = 1; i <= sh.faces.Extent(); ++i) {
                    int idx = out.shape->faces.FindIndex(sh.faces.FindKey(i));
                    if (idx > 0) { out.history.push_back(0); out.history.push_back(i - 1); out.history.push_back(idx - 1); }
                }
                return true;
            };
            // First the simple offset (every face moved along its normals, the moved faces joined again): seconds on a body of many smooth freeform faces, where the offset that
            // works out the meeting of the moved faces takes minutes. Its cavity is taken when it is a closed shell at the right distance; a body with sharp edges that the wall has
            // to follow does not give one, and the offset with joined faces is made.
            if (!arcs) {
                try {
                    BRepOffsetAPI_MakeOffsetShape simple;
                    {
                        StageTimer st("shell: the simple offset");
                        simple.PerformBySimple(sh.s, signed_offset);
                    }
                    check_cancelled();
                    if (simple.IsDone() && !simple.Shape().IsNull()) {
                        TopoDS_Shell ss;
                        OpResult quick;
                        if (one_shell(simple.Shape(), ss) && BRep_Tool::IsClosed(ss) && from_two_shells(simple.Shape(), quick)) return quick;
                    }
                } catch (const Standard_Failure&) {
                    // the simple way does not take this body: the other one follows
                }
                check_cancelled();
            }
            BRepOffsetAPI_MakeOffsetShape off;
            {
                StageTimer st("shell: the offset surface");
                off.PerformByJoin(sh.s, signed_offset, 1e-4, BRepOffset_Skin, false, false, jt, false, progress());
            }
            check_cancelled();
            if (!off.IsDone()) fail("the cavity cannot be made (the walls are thicker than the body allows)");
            TopoDS_Shape cavity = off.Shape();
            if (cavity.IsNull()) fail("the cavity is empty");
            OpResult two;
            if (from_two_shells(cavity, two)) return two;
            StageTimer st("shell: the subtraction");
            BRepAlgoAPI_Cut cut;
            TopTools_ListOfShape cut_args, cut_tools;
            // a copy of the body (see copied); the history is read back to the faces of the body below
            const TopoDS_Shape body_copy = copied(sh.s);
            cut_args.Append(thickness < 0 ? body_copy : cavity);
            cut_tools.Append(thickness < 0 ? cavity : body_copy);
            cut.SetArguments(cut_args);
            cut.SetTools(cut_tools);
            cut.SetToFillHistory(true);
            cut.Build(progress());
            check_cancelled();
            if (!cut.IsDone() || cut.HasErrors()) fail("the hollow body cannot be made");
            // the faces of the copy are numbered as those of the body
            const Shape copy_shape(body_copy);
            return make_result(first_solid(cut.Shape()), cut.History(), &copy_shape, nullptr);
        }
        TopTools_ListOfShape rem;
        for (uint32_t f : faces) rem.Append(face_at(sh, f));
        BRepOffsetAPI_MakeThickSolid mk;
        mk.MakeThickSolidByJoin(sh.s, rem, thickness, 1e-4, BRepOffset_Skin, false, false, jt, false, progress());
        check_cancelled();
        if (!mk.IsDone()) fail("the shell cannot be made (a wall is thicker than the body allows, or a small feature is thinner than the wall)");
        TopoDS_Shape res = mk.Shape();
        if (res.IsNull()) fail("the shell is empty");
        r.shape = wrap(first_solid(res));
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            const TopoDS_Shape& f = sh.faces.FindKey(i);
            if (mk.IsDeleted(f)) continue;
            bool any = false;
            for (const TopoDS_Shape& g : mk.Modified(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            for (const TopoDS_Shape& g : mk.Generated(f)) {
                int idx = r.shape->faces.FindIndex(g);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); any = true; }
            }
            if (!any) {
                int idx = r.shape->faces.FindIndex(f);
                if (idx > 0) { r.history.push_back(0); r.history.push_back(i - 1); r.history.push_back(idx - 1); }
            }
        }
        return r;
    });
}

// Scan for the recognition of rounds and chamfers from the geometry. Result: nf, ne, then per face (kind, radius of a round: the
// radius of a cylinder or sphere and the tube radius of a torus; 0 otherwise) and per edge (face a, face b, angle between the outward
// normals at the middle of the edge, convexity +1/-1/0). The faces are -1 when the edge does not have exactly two faces.
rust::Vec<double> blend_scan(const Shape& sh) {
    return guarded("blend_scan", [&] {
        rust::Vec<double> out;
        int nf = sh.faces.Extent(), ne = sh.edges.Extent();
        out.push_back(nf); out.push_back(ne);
        for (int i = 1; i <= nf; ++i) {
            BRepAdaptor_Surface sf(TopoDS::Face(sh.faces.FindKey(i)));
            double kind = 5, r = 0;
            switch (sf.GetType()) {
                case GeomAbs_Plane: kind = 0; break;
                case GeomAbs_Cylinder: kind = 1; r = sf.Cylinder().Radius(); break;
                case GeomAbs_Cone: kind = 2; break;
                case GeomAbs_Sphere: kind = 3; r = sf.Sphere().Radius(); break;
                case GeomAbs_Torus: kind = 4; r = sf.Torus().MinorRadius(); break;
                default: break;
            }
            out.push_back(kind); out.push_back(r);
        }
        TopTools_IndexedDataMapOfShapeListOfShape anc;
        TopExp::MapShapesAndAncestors(sh.s, TopAbs_EDGE, TopAbs_FACE, anc);
        for (int i = 1; i <= ne; ++i) {
            const TopoDS_Edge& e = TopoDS::Edge(sh.edges.FindKey(i));
            std::vector<TopoDS_Face> fs;
            int k = anc.FindIndex(e);
            if (k > 0) {
                for (const TopoDS_Shape& f : anc.FindFromIndex(k)) {
                    bool dup = false;
                    for (auto& g : fs) if (g.IsSame(f)) dup = true;
                    if (!dup) fs.push_back(TopoDS::Face(f));
                }
            }
            if (fs.size() != 2 || BRep_Tool::Degenerated(e)) {
                out.push_back(-1); out.push_back(-1); out.push_back(0); out.push_back(0);
                continue;
            }
            gp_Vec n[2], d_in[2];
            bool ok = true;
            for (int j = 0; j < 2 && ok; ++j) {
                TopoDS_Edge eo = e;
                for (TopExp_Explorer ex(fs[j], TopAbs_EDGE); ex.More(); ex.Next())
                    if (ex.Current().IsSame(e)) { eo = TopoDS::Edge(ex.Current()); break; }
                double pf, pl;
                Handle(Geom2d_Curve) c2 = BRep_Tool::CurveOnSurface(eo, fs[j], pf, pl);
                if (c2.IsNull()) { ok = false; break; }
                double t = 0.5 * (pf + pl);
                gp_Pnt2d uv = c2->Value(t);
                BRepGProp_Face gf(fs[j]);
                gp_Pnt pnt; gp_Vec nn;
                gf.Normal(uv.X(), uv.Y(), pnt, nn);
                if (nn.Magnitude() < 1e-12) { ok = false; break; }
                nn.Normalize();
                BRepAdaptor_Curve c(eo);
                gp_Pnt pp; gp_Vec tg;
                c.D1(t, pp, tg);
                if (tg.Magnitude() < 1e-12) { ok = false; break; }
                tg.Normalize();
                if (eo.Orientation() == TopAbs_REVERSED) tg.Reverse();
                n[j] = nn;
                d_in[j] = nn.Crossed(tg);
            }
            if (!ok) { out.push_back(-1); out.push_back(-1); out.push_back(0); out.push_back(0); continue; }
            double cs = std::max(-1.0, std::min(1.0, n[0].Dot(n[1])));
            double ang = std::acos(cs);
            double s = d_in[1].Dot(n[0]);
            double conv = 0;
            if (ang > 1e-3) conv = s < 0 ? 1 : -1;
            out.push_back(sh.faces.FindIndex(fs[0]) - 1);
            out.push_back(sh.faces.FindIndex(fs[1]) - 1);
            out.push_back(ang);
            out.push_back(conv);
        }
        return out;
    });
}

rust::Vec<uint32_t> blend_chain(const Shape& sh, rust::Slice<const uint32_t> edges, bool chamfer) {
    return guarded("blend_chain", [&] {
        rust::Vec<uint32_t> out;
        auto collect = [&](auto& mk) {
            for (uint32_t e : edges) mk.Add(1.0, edge_at(sh, e));
            for (int c = 1; c <= mk.NbContours(); ++c) {
                for (int j = 1; j <= mk.NbEdges(c); ++j) {
                    int idx = sh.edges.FindIndex(mk.Edge(c, j));
                    if (idx > 0) {
                        uint32_t v = (uint32_t)(idx - 1);
                        bool dup = false;
                        for (uint32_t o : out) if (o == v) dup = true;
                        if (!dup) out.push_back(v);
                    }
                }
            }
        };
        if (chamfer) { BRepFilletAPI_MakeChamfer mk(sh.s); collect(mk); }
        else { BRepFilletAPI_MakeFillet mk(sh.s); collect(mk); }
        return out;
    });
}

std::shared_ptr<Shape> edge_face(const Shape& sh, uint32_t index) {
    return guarded("edge_face", [&] {
        const TopoDS_Edge& e = edge_at(sh, index);
        BRepBuilderAPI_MakeWire mw(e);
        if (!mw.IsDone()) fail("the edge does not form a closed outline");
        if (!BRep_Tool::IsClosed(mw.Wire())) fail("the edge is not a closed loop");
        BRepBuilderAPI_MakeFace mf(mw.Wire(), true);
        if (!mf.IsDone()) fail("the edge loop is not flat");
        return wrap(mf.Face());
    });
}

std::unique_ptr<Loft> new_loft(bool ruled) { return std::make_unique<Loft>(ruled); }

void loft_add(Loft& l, const Shape& face) {
    guarded("loft_add", [&] {
        TopoDS_Face f;
        if (face.s.ShapeType() == TopAbs_FACE) f = TopoDS::Face(face.s);
        else {
            TopExp_Explorer ex(face.s, TopAbs_FACE);
            if (!ex.More()) fail("a profile is not a face");
            f = TopoDS::Face(ex.Current());
        }
        TopoDS_Wire outer = BRepTools::OuterWire(f);
        std::vector<TopoDS_Wire> inner;
        for (TopExp_Explorer ex(f, TopAbs_WIRE); ex.More(); ex.Next()) {
            TopoDS_Wire w = TopoDS::Wire(ex.Current());
            if (!w.IsSame(outer)) inner.push_back(w);
        }
        if (l.outer.empty()) {
            l.holes = inner.size();
        } else if (inner.size() != l.holes) {
            fail("all profiles must have the same number of holes");
        }
        l.outer.push_back(outer);
        l.inner.push_back(inner);
        return 0;
    });
}

std::shared_ptr<Shape> loft_finish(Loft& l) {
    return guarded("loft", [&] {
        check_cancelled();
        if (l.outer.size() < 2) fail("a loft needs at least two profiles");
        auto build = [&](const std::vector<TopoDS_Wire>& wires) {
            BRepOffsetAPI_ThruSections ts(true, l.ruled, 1e-6);
            ts.CheckCompatibility(true);
            for (const auto& w : wires) ts.AddWire(w);
            ts.Build(progress());
            check_cancelled();
            if (!ts.IsDone()) fail("the profiles cannot be joined (they may be too different or cross each other)");
            return ts.Shape();
        };
        TopoDS_Shape result = build(l.outer);
        for (size_t k = 0; k < l.holes; ++k) {
            std::vector<TopoDS_Wire> ws;
            for (const auto& v : l.inner) ws.push_back(v[k]);
            TopoDS_Shape hole = build(ws);
            result = cut_cancellable(result, hole, "the inner contours could not be subtracted");
        }
        return wrap(first_solid(result));
    });
}


// A body through sections that are given as rows of points: `per` points in each (x y z), every section a closed smooth curve through its points. All the curves have the same
// knots (the parameter of a point is its number), so the surface through them is one face with as many poles as there are points, whatever the number of sections. `tips`: a
// point before the first section and one after the last (flag, x, y, z each): the body closes there in a round end instead of a flat one.
std::shared_ptr<Shape> loft_points(rust::Slice<const double> pts, size_t per, std::array<double, 8> tips) {
    return guarded("loft_points", [&] {
        check_cancelled();
        if (per < 3 || pts.size() % (3 * per) != 0) fail("malformed sections");
        const size_t n = pts.size() / (3 * per);
        if (n < 2) fail("a loft needs at least two sections");
        auto build = [&](bool check) {
            BRepOffsetAPI_ThruSections ts(true, false, 1e-6);
            ts.CheckCompatibility(check);
            if (tips[0] > 0.5) ts.AddVertex(BRepBuilderAPI_MakeVertex(gp_Pnt(tips[1], tips[2], tips[3])).Vertex());
            for (size_t k = 0; k < n; ++k) {
                Handle(TColgp_HArray1OfPnt) p = new TColgp_HArray1OfPnt(1, (int)per);
                Handle(TColStd_HArray1OfReal) par = new TColStd_HArray1OfReal(1, (int)per + 1);
                for (size_t i = 0; i < per; ++i) {
                    const size_t o = 3 * (k * per + i);
                    p->SetValue((int)i + 1, gp_Pnt(pts[o], pts[o + 1], pts[o + 2]));
                    par->SetValue((int)i + 1, (double)i);
                }
                par->SetValue((int)per + 1, (double)per);
                GeomAPI_Interpolate ip(p, par, Standard_True, 1e-9);
                ip.Perform();
                if (!ip.IsDone()) fail("a section could not be made a smooth curve (two of its points may be the same)");
                BRepBuilderAPI_MakeEdge me(ip.Curve());
                if (!me.IsDone()) fail("a section could not be made");
                BRepBuilderAPI_MakeWire mw(me.Edge());
                ts.AddWire(mw.Wire());
            }
            if (tips[4] > 0.5) ts.AddVertex(BRepBuilderAPI_MakeVertex(gp_Pnt(tips[5], tips[6], tips[7])).Vertex());
            ts.Build(progress());
            check_cancelled();
            if (!ts.IsDone()) fail("the sections cannot be joined (they may cross each other)");
            return ts.Shape();
        };
        TopoDS_Shape result;
        try {
            // the sections are made to fit each other: the same knots, the same start, the same direction
            result = build(false);
        } catch (const Standard_Failure&) {
            result = build(true);
        }
        return wrap(first_solid(result));
    });
}

// The body with every face moved by `distance` along its outward normal (negative: inwards). `arcs`: an edge that opens is rounded, otherwise the moved faces are made to
// meet in an edge again.
std::shared_ptr<Shape> offset_solid(const Shape& sh, double distance, bool arcs) {
    return guarded("offset_solid", [&] {
        check_cancelled();
        BRepOffsetAPI_MakeOffsetShape off;
        off.PerformByJoin(sh.s, distance, 1e-4, BRepOffset_Skin, false, false, arcs ? GeomAbs_Arc : GeomAbs_Intersection, false, progress());
        check_cancelled();
        if (!off.IsDone() || off.Shape().IsNull()) fail("the offset cannot be made (the distance is larger than the body allows)");
        TopoDS_Shape r = off.Shape();
        if (r.ShapeType() != TopAbs_SOLID) {
            TopExp_Explorer ex(r, TopAbs_SHELL);
            if (!ex.More()) fail("the offset is not a closed body");
            BRepBuilderAPI_MakeSolid ms(TopoDS::Shell(ex.Current()));
            if (!ms.IsDone()) fail("the offset is not a closed body");
            r = ms.Solid();
        }
        TopoDS_Solid solid = TopoDS::Solid(first_solid(r));
        GProp_GProps v;
        volume_props(solid, v);
        if (v.Mass() < 0) solid.Reverse();
        return wrap(solid);
    });
}

// How far each of the points (x y z) is from the surface of the shape.
rust::Vec<double> points_to_surface(const Shape& sh, rust::Slice<const double> pts) {
    return guarded("points_to_surface", [&] {
        rust::Vec<double> out;
        BRep_Builder bb;
        TopoDS_Compound faces;
        bb.MakeCompound(faces);
        for (TopExp_Explorer ex(sh.s, TopAbs_FACE); ex.More(); ex.Next()) bb.Add(faces, ex.Current());
        for (size_t i = 0; i + 2 < pts.size(); i += 3) {
            check_cancelled();
            BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(gp_Pnt(pts[i], pts[i + 1], pts[i + 2])).Vertex(), faces);
            out.push_back(d.IsDone() ? d.Value() : -1.0);
        }
        return out;
    });
}

// ---- paths (3D curves) and sweeps ----

// Records: 1 line (a, b: 6 numbers) | 2 arc (a, mid, b: 9) | 3 helix (origin 3, axis 3, x direction 3, radius, pitch, turns,
// hand 1 or -1, start angle in radians, cone half angle in radians: 17 numbers).
std::shared_ptr<Shape> make_path(rust::Slice<const double> d) {
    return guarded("make_path", [&] {
        BRepBuilderAPI_MakeWire mw;
        size_t i = 0;
        auto P = [&](size_t k) { return gp_Pnt(d[k], d[k + 1], d[k + 2]); };
        while (i < d.size()) {
            int kind = (int)d[i++];
            if (kind == 1) {
                gp_Pnt a = P(i), b = P(i + 3);
                i += 6;
                if (a.Distance(b) < 1e-9) fail("a line segment of the path has no length");
                BRepBuilderAPI_MakeEdge me(a, b);
                if (!me.IsDone()) fail("a line segment of the path cannot be built");
                mw.Add(me.Edge());
            } else if (kind == 2) {
                gp_Pnt a = P(i), m = P(i + 3), b = P(i + 6);
                i += 9;
                GC_MakeArcOfCircle arc(a, m, b);
                if (!arc.IsDone()) fail("an arc of the path cannot be built (its points are on one line)");
                BRepBuilderAPI_MakeEdge me(arc.Value());
                if (!me.IsDone()) fail("an arc of the path cannot be built");
                mw.Add(me.Edge());
            } else if (kind == 3) {
                gp_Pnt o = P(i);
                gp_Dir z(d[i + 3], d[i + 4], d[i + 5]), xd(d[i + 6], d[i + 7], d[i + 8]);
                double radius = d[i + 9], pitch = d[i + 10], turns = d[i + 11], hand = d[i + 12], start = d[i + 13], cone = d[i + 14];
                i += 15;
                if (radius <= 1e-9 || std::fabs(pitch) < 1e-9 || turns <= 1e-9) fail("the helix needs a positive diameter, pitch and height");
                // keep the x direction perpendicular to the axis
                gp_Dir x = z.Crossed(xd.Crossed(z));
                gp_Ax3 ax(o, z, x);
                const double two_pi = 2.0 * M_PI;
                Handle(Geom_Surface) surf;
                double dv = pitch;
                if (std::fabs(cone) > 1e-9) {
                    // a conical surface: v runs along the generatrix, the axial advance is v * cos(cone)
                    // a positive angle opens along the axis, a negative one narrows along it
                    surf = new Geom_ConicalSurface(ax, cone, radius);
                    dv = pitch / std::cos(cone);
                } else {
                    surf = new Geom_CylindricalSurface(ax, radius);
                }
                gp_Dir2d dir(hand * two_pi, dv);
                Handle(Geom2d_Line) l2 = new Geom2d_Line(gp_Pnt2d(start, 0.0), dir);
                double len = turns * std::sqrt(two_pi * two_pi + dv * dv);
                // Pieces of at most half a turn. One long edge makes the sweep very slow (a single huge approximation), and a
                // face that wraps a whole turn around a cylinder makes OCCT miss or botch its intersections with that cylinder
                // (the swept spring was lost or came out inside out when combined with the cylinder it winds on).
                int pieces = std::max(1, (int)std::ceil(turns * 2.0 - 1e-9));
                for (int k = 0; k < pieces; ++k) {
                    double t0 = len * k / pieces, t1 = len * (k + 1) / pieces;
                    BRepBuilderAPI_MakeEdge me(l2, surf, t0, t1);
                    if (!me.IsDone()) fail("the helix cannot be built");
                    TopoDS_Edge e = me.Edge();
                    BRepLib::BuildCurves3d(e);
                    mw.Add(e);
                }
            } else {
                fail("unknown path record");
            }
        }
        if (!mw.IsDone()) fail("the segments of the path do not join into one chain");
        return wrap(mw.Wire());
    });
}

std::shared_ptr<Shape> edges_wire(const Shape& sh, rust::Slice<const uint32_t> edges) {
    return guarded("edges_wire", [&] {
        TopTools_ListOfShape list;
        for (uint32_t e : edges) list.Append(edge_at(sh, e));
        BRepBuilderAPI_MakeWire mw;
        mw.Add(list);
        if (!mw.IsDone()) fail("the selected edges do not form one connected chain");
        return wrap(mw.Wire());
    });
}

// start point, start tangent, end point, end tangent, length, closed (1/0)
rust::Vec<double> path_info(const Shape& path) {
    return guarded("path_info", [&] {
        BRepAdaptor_CompCurve cc(TopoDS::Wire(path.s));
        rust::Vec<double> out;
        for (double t : {cc.FirstParameter(), cc.LastParameter()}) {
            gp_Pnt p; gp_Vec v;
            cc.D1(t, p, v);
            double m = v.Magnitude();
            if (m > 1e-12) v.Divide(m);
            for (double x : {p.X(), p.Y(), p.Z(), v.X(), v.Y(), v.Z()}) out.push_back(x);
        }
        GProp_GProps gp;
        BRepGProp::LinearProperties(path.s, gp);
        out.push_back(gp.Mass());
        out.push_back(path.s.Closed() ? 1.0 : 0.0);
        return out;
    });
}

// points along the path, x y z each, with at most `deflection` mm between the polyline and the curve
rust::Vec<double> path_points(const Shape& path, double deflection) {
    return guarded("path_points", [&] {
        BRepAdaptor_CompCurve cc(TopoDS::Wire(path.s));
        rust::Vec<double> out;
        GCPnts_QuasiUniformDeflection qd(cc, deflection);
        if (!qd.IsDone()) fail("the path cannot be drawn");
        for (int i = 1; i <= qd.NbPoints(); ++i) {
            gp_Pnt p = qd.Value(i);
            out.push_back(p.X()); out.push_back(p.Y()); out.push_back(p.Z());
        }
        return out;
    });
}

// Sweeps a flat face along a path. Holes of the face are swept separately and subtracted. `fixed` keeps the profile at a
// constant orientation to the direction (ax, ay, az) (the axis of a helix); `rounded` rounds the corners of the path.
std::shared_ptr<Shape> sweep_face(const Shape& face, const Shape& path, bool fixed, double ax, double ay, double az, bool rounded) {
    return guarded("sweep", [&] {
        check_cancelled();
        TopoDS_Face f = TopoDS::Face(face.s);
        TopoDS_Wire outer = BRepTools::OuterWire(f);
        auto pipe = [&](const TopoDS_Wire& profile) {
            BRepOffsetAPI_MakePipeShell mk(TopoDS::Wire(path.s));
            if (fixed) mk.SetMode(gp_Dir(ax, ay, az));
            mk.SetTransitionMode(rounded ? BRepBuilderAPI_RoundCorner : BRepBuilderAPI_RightCorner);
            mk.Add(profile, Standard_False, Standard_False);
            {
                StageTimer st("pipe shell");
                mk.Build(progress());
            }
            check_cancelled();
            if (!mk.IsDone()) fail("the profile cannot be swept along this path (the path may turn too sharply for the profile)");
            if (!mk.MakeSolid()) fail("the swept surface cannot be closed into a solid");
            return mk.Shape();
        };
        TopoDS_Shape result = pipe(outer);
        for (TopExp_Explorer ex(f, TopAbs_WIRE); ex.More(); ex.Next()) {
            TopoDS_Wire w = TopoDS::Wire(ex.Current());
            if (w.IsSame(outer)) continue;
            TopoDS_Shape hole = pipe(w);
            result = cut_cancellable(result, hole, "the hole of the profile could not be subtracted");
        }
        return wrap(first_solid(result));
    });
}

// ---- a join of two flat profiles that leaves each of them square to its plane ----

static TopoDS_Face flat_face_of(const Shape& face) {
    if (face.s.ShapeType() == TopAbs_FACE) return TopoDS::Face(face.s);
    TopExp_Explorer ex(face.s, TopAbs_FACE);
    if (!ex.More()) fail("a profile is not a face");
    return TopoDS::Face(ex.Current());
}

// The middle of a flat face (the centre of its area), its normal as the face is turned, its area, how far its outline reaches from the middle, and the number of its holes: 9 numbers.
rust::Vec<double> face_frame(const Shape& face) {
    return guarded("face_frame", [&] {
        TopoDS_Face f = flat_face_of(face);
        BRepAdaptor_Surface sf(f);
        if (sf.GetType() != GeomAbs_Plane) fail("a profile is not flat");
        GProp_GProps props;
        BRepGProp::SurfaceProperties(f, props);
        gp_Pnt c = props.CentreOfMass();
        gp_Dir n = sf.Plane().Axis().Direction();
        if (f.Orientation() == TopAbs_REVERSED) n.Reverse();
        double reach = 0.0;
        TopoDS_Wire outer = BRepTools::OuterWire(f);
        for (TopExp_Explorer ex(outer, TopAbs_EDGE); ex.More(); ex.Next()) {
            BRepAdaptor_Curve cu(TopoDS::Edge(ex.Current()));
            for (int i = 0; i <= 16; ++i) {
                double t = cu.FirstParameter() + (cu.LastParameter() - cu.FirstParameter()) * i / 16.0;
                reach = std::max(reach, cu.Value(t).Distance(c));
            }
        }
        int holes = 0;
        for (TopExp_Explorer ex(f, TopAbs_WIRE); ex.More(); ex.Next()) {
            if (!ex.Current().IsSame(outer)) holes++;
        }
        rust::Vec<double> out;
        for (double v : {c.X(), c.Y(), c.Z(), n.X(), n.Y(), n.Z(), props.Mass(), reach, (double)holes}) out.push_back(v);
        return out;
    });
}

// A rigid motion (or a mirror image) from 12 numbers: the rows of a 3x4 matrix.
static gp_Trsf trsf_of(const std::array<double, 12>& m) {
    gp_Trsf t;
    t.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
    return t;
}

static bool face_matches_trsf(const Shape& a, const Shape& b, const gp_Trsf& rot);

// Whether the flat face `a`, turned by `angle` round the axis, lies on the flat face `b`: the outlines and the holes of the two are the same curves in space.
bool face_matches_turned(const Shape& a, const Shape& b, std::array<double, 3> p, std::array<double, 3> d, double angle) {
    try {
        gp_Trsf rot;
        rot.SetRotation(gp_Ax1(gp_Pnt(p[0], p[1], p[2]), gp_Dir(d[0], d[1], d[2])), angle);
        return face_matches_trsf(a, b, rot);
    } catch (...) {
        return false;
    }
}

// Whether the flat face `a`, moved (or mirrored) by the matrix `m`, lies on the flat face `b`.
bool face_matches_moved(const Shape& a, const Shape& b, std::array<double, 12> m) {
    try {
        return face_matches_trsf(a, b, trsf_of(m));
    } catch (...) {
        return false;
    }
}

// A copy of the shape moved (or mirrored) by the matrix `m`.
std::shared_ptr<Shape> moved_copy(const Shape& shape, std::array<double, 12> m) {
    return guarded("moved_copy", [&] {
        BRepBuilderAPI_Transform mk(shape.s, trsf_of(m), true);
        if (!mk.IsDone()) fail("the shape could not be moved");
        return wrap(mk.Shape());
    });
}

// How far the flat face reaches along the direction `d`: the largest value of (q . d) over its points q (exact: the distance of its outline from a plane far out along `d`).
double face_extent(const Shape& face, std::array<double, 3> d) {
    return guarded("face_extent", [&] {
        TopoDS_Face f = flat_face_of(face);
        gp_Dir dir(d[0], d[1], d[2]);
        Bnd_Box box;
        BRepBndLib::Add(f, box);
        double x0, y0, z0, x1, y1, z1;
        box.Get(x0, y0, z0, x1, y1, z1);
        gp_Pnt mid((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
        double size = std::sqrt(box.SquareExtent()) + 1.0;
        gp_Pnt beyond = mid.Translated(gp_Vec(dir) * (4.0 * size));
        gp_Pln pl(beyond, dir);
        TopoDS_Face plane = BRepBuilderAPI_MakeFace(pl, -4.0 * size, 4.0 * size, -4.0 * size, 4.0 * size).Face();
        BRepExtrema_DistShapeShape dist(BRepTools::OuterWire(f), plane);
        if (!dist.IsDone() || dist.NbSolution() == 0) fail("the reach of a profile could not be measured");
        double far_along = beyond.X() * dir.X() + beyond.Y() * dir.Y() + beyond.Z() * dir.Z();
        return far_along - dist.Value();
    });
}

static bool face_matches_trsf(const Shape& a, const Shape& b, const gp_Trsf& rot) {
    try {
        KernelLock lock;
        TopoDS_Face fa = flat_face_of(a), fb = flat_face_of(b);
        BRep_Builder bb;
        TopoDS_Compound wb;
        bb.MakeCompound(wb);
        int nb = 0, na = 0;
        for (TopExp_Explorer ex(fb, TopAbs_WIRE); ex.More(); ex.Next()) { bb.Add(wb, ex.Current()); nb++; }
        Bnd_Box box;
        BRepBndLib::Add(fb, box);
        const double tol = 1e-6 * std::sqrt(box.SquareExtent()) + 1e-7;
        for (TopExp_Explorer ew(fa, TopAbs_WIRE); ew.More(); ew.Next()) {
            na++;
            for (TopExp_Explorer ex(ew.Current(), TopAbs_EDGE); ex.More(); ex.Next()) {
                BRepAdaptor_Curve cu(TopoDS::Edge(ex.Current()));
                for (int i = 0; i < 12; ++i) {
                    double t = cu.FirstParameter() + (cu.LastParameter() - cu.FirstParameter()) * (i + 0.5) / 12.0;
                    gp_Pnt q = cu.Value(t).Transformed(rot);
                    BRepExtrema_DistShapeShape dist(BRepBuilderAPI_MakeVertex(q).Vertex(), wb);
                    if (!dist.IsDone() || dist.Value() > tol) return false;
                }
            }
        }
        return na == nb;
    } catch (...) {
        return false;
    }
}

// The wires of a flat face, the outer one first, then the holes in the order of the face.
static std::vector<TopoDS_Wire> face_wires(const TopoDS_Face& f) {
    std::vector<TopoDS_Wire> v;
    TopoDS_Wire outer = BRepTools::OuterWire(f);
    v.push_back(outer);
    for (TopExp_Explorer ex(f, TopAbs_WIRE); ex.More(); ex.Next()) {
        TopoDS_Wire w = TopoDS::Wire(ex.Current());
        if (!w.IsSame(outer)) v.push_back(w);
    }
    return v;
}

// A piece of a wire: the curve, run from u0 to u1 (u1 is below u0 when the wire runs against the curve).
struct WirePiece {
    Handle(Geom_Curve) c;
    double u0, u1;
};

// The edges of a wire one after the other, each the way the wire runs.
static std::vector<WirePiece> wire_pieces(const TopoDS_Wire& w) {
    std::vector<WirePiece> ps;
    for (BRepTools_WireExplorer ex(w); ex.More(); ex.Next()) {
        TopoDS_Edge e = ex.Current();
        if (BRep_Tool::Degenerated(e)) continue;
        double f, l;
        TopLoc_Location loc;
        Handle(Geom_Curve) c = BRep_Tool::Curve(e, loc, f, l);
        if (c.IsNull()) continue;
        if (!loc.IsIdentity()) c = Handle(Geom_Curve)::DownCast(c->Transformed(loc.Transformation()));
        if (e.Orientation() == TopAbs_REVERSED) ps.push_back({c, l, f});
        else ps.push_back({c, f, l});
    }
    return ps;
}

// The points of the loops of a flat face (the outer one first, then the holes): for each loop the number of its points, then the points (x y z each), from where the wire starts round to
// where it ends, `per_edge` points along each edge.
rust::Vec<double> face_loops(const Shape& face, size_t per_edge) {
    return guarded("face_loops", [&] {
        TopoDS_Face f = flat_face_of(face);
        rust::Vec<double> out;
        const int steps = (int)std::max<size_t>(per_edge, 2);
        for (const TopoDS_Wire& w : face_wires(f)) {
            std::vector<gp_Pnt> pts;
            for (const WirePiece& p : wire_pieces(w)) {
                for (int i = 0; i < steps; ++i) pts.push_back(p.c->Value(p.u0 + (p.u1 - p.u0) * i / steps));
            }
            out.push_back((double)pts.size());
            for (const gp_Pnt& q : pts) {
                out.push_back(q.X());
                out.push_back(q.Y());
                out.push_back(q.Z());
            }
        }
        return out;
    });
}

// The wire `w` made again so that it starts at its point nearest to `p` and runs on towards `q` (a point a little further along the wire): every edge runs the way the wire does, so the wire
// has no other way to be read. A closed periodic curve (a circle) stays one edge.
static TopoDS_Wire restart_wire(const TopoDS_Wire& w, const gp_Pnt& p, const gp_Pnt& q) {
    std::vector<WirePiece> ps = wire_pieces(w);
    if (ps.empty()) fail("a profile has no edges");
    size_t k = 0;
    double u = ps[0].u0, best = 1e300;
    for (size_t i = 0; i < ps.size(); ++i) {
        double lo = std::min(ps[i].u0, ps[i].u1), hi = std::max(ps[i].u0, ps[i].u1);
        GeomAPI_ProjectPointOnCurve pr(p, ps[i].c, lo, hi);
        double d = 1e300, ui = lo;
        if (pr.NbPoints() > 0) {
            d = pr.LowerDistance();
            ui = pr.LowerDistanceParameter();
        }
        for (double e : {lo, hi}) {
            double de = ps[i].c->Value(e).Distance(p);
            if (de < d) { d = de; ui = e; }
        }
        if (d < best) { best = d; k = i; u = ui; }
    }
    // the way the wire runs at the point, against the way it should run
    gp_Pnt at;
    gp_Vec d1;
    ps[k].c->D1(u, at, d1);
    if (ps[k].u1 < ps[k].u0) d1.Reverse();
    if (d1.Dot(gp_Vec(at, q)) < 0.0) {
        std::reverse(ps.begin(), ps.end());
        for (WirePiece& x : ps) std::swap(x.u0, x.u1);
        k = ps.size() - 1 - k;
    }
    std::vector<WirePiece> run;
    const double tol = 1e-7;
    if (ps.size() == 1 && ps[0].c->IsPeriodic() && ps[0].c->Value(ps[0].u0).Distance(ps[0].c->Value(ps[0].u1)) < tol) {
        double span = ps[0].u1 - ps[0].u0;
        run.push_back({ps[0].c, u, u + span});
    } else {
        const WirePiece& pk = ps[k];
        bool at_start = pk.c->Value(pk.u0).Distance(pk.c->Value(u)) < tol;
        bool at_end = pk.c->Value(pk.u1).Distance(pk.c->Value(u)) < tol;
        size_t first = at_end ? (k + 1) % ps.size() : k;
        if (at_start || at_end) {
            for (size_t i = 0; i < ps.size(); ++i) run.push_back(ps[(first + i) % ps.size()]);
        } else {
            run.push_back({pk.c, u, pk.u1});
            for (size_t i = 1; i < ps.size(); ++i) run.push_back(ps[(k + i) % ps.size()]);
            run.push_back({pk.c, pk.u0, u});
        }
    }
    BRepBuilderAPI_MakeWire mw;
    for (const WirePiece& x : run) {
        TopoDS_Edge e;
        if (x.u0 < x.u1) {
            e = BRepBuilderAPI_MakeEdge(x.c, x.u0, x.u1).Edge();
        } else {
            Handle(Geom_Curve) r = x.c->Reversed();
            e = BRepBuilderAPI_MakeEdge(r, x.c->ReversedParameter(x.u0), x.c->ReversedParameter(x.u1)).Edge();
        }
        mw.Add(e);
        if (!mw.IsDone()) fail("a profile could not be made again from its start");
    }
    return mw.Wire();
}

// A body from the flat face `a` to the flat face `b` along a path (a Bezier curve of four poles that leaves `a` and arrives at `b` square to them): the outline changes smoothly from the one to the
// other along the path. `marks` pairs the wires: for each pair the wire of `a` and the wire of `b` (their numbers, the outer ones first), then for each of the two the point where it starts and a
// point a little further along it (14 numbers a pair), so that the two outlines run the same way round the path and start at points that belong together. `aux` (points, x y z each) is a curve
// beside the path that turns the sections with it (without it the sections turn as the corrected Frenet frame of the path does). The 15th number of a pair says how the two are joined (see `pipe`).
// The holes are joined the same way and taken out.
std::shared_ptr<Shape> loft_along(const Shape& a, const Shape& b, rust::Slice<const double> poles, rust::Slice<const double> aux, rust::Slice<const double> marks) {
    return guarded("loft_along", [&] {
        check_cancelled();
        if (poles.size() != 12) fail("the path needs four poles");
        TopoDS_Face fa = flat_face_of(a), fb = flat_face_of(b);
        TColgp_Array1OfPnt pp(1, 4);
        for (int i = 0; i < 4; ++i) pp.SetValue(i + 1, gp_Pnt(poles[3 * i], poles[3 * i + 1], poles[3 * i + 2]));
        Handle(Geom_BezierCurve) curve = new Geom_BezierCurve(pp);
        BRepBuilderAPI_MakeEdge me(curve);
        if (!me.IsDone()) fail("the path between the profiles cannot be built");
        TopoDS_Wire spine = BRepBuilderAPI_MakeWire(me.Edge()).Wire();
        TopoDS_Vertex v0, v1;
        TopExp::Vertices(spine, v0, v1);
        TopoDS_Wire guide;
        if (aux.size() >= 12) {
            const int n = (int)(aux.size() / 3);
            Handle(TColgp_HArray1OfPnt) ap = new TColgp_HArray1OfPnt(1, n);
            for (int i = 0; i < n; ++i) ap->SetValue(i + 1, gp_Pnt(aux[3 * i], aux[3 * i + 1], aux[3 * i + 2]));
            GeomAPI_Interpolate gi(ap, Standard_False, 1e-9);
            gi.Perform();
            if (!gi.IsDone()) fail("the guide of the sections cannot be built");
            guide = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gi.Curve()).Edge()).Wire();
        }
        std::vector<TopoDS_Wire> wa = face_wires(fa), wb = face_wires(fb);
        if (wa.size() != wb.size()) fail("all profiles must have the same number of holes");
        if (marks.size() != 15 * wa.size()) fail("every wire of the profiles needs its start");
        // `scale` 1: the second outline is the first one carried along the path, one section is swept; another number above 0: the second outline is the first one that grows by that much, one
        // section is swept and grows along an S curve (it starts and ends without growing, so the join stays tangent to the walls at both ends; a guide does not go with a growth, the corrected
        // Frenet frame turns the section); 0: the two outlines are joined from the one to the other
        auto pipe = [&](const TopoDS_Wire& first, const TopoDS_Wire& last, double scale) {
            BRepOffsetAPI_MakePipeShell mk(spine);
            const bool grows = scale > 0.0 && std::fabs(scale - 1.0) > 1e-9;
            if (guide.IsNull() || grows) mk.SetMode(Standard_False);
            else mk.SetMode(guide, Standard_False, BRepFill_NoContact);
            if (grows) {
                Handle(Law_S) law = new Law_S();
                law->Set(curve->FirstParameter(), 1.0, curve->LastParameter(), scale);
                mk.SetLaw(first, law, v0, Standard_False, Standard_True);
            } else {
                // each section is laid square to the path where it is (without it the last one comes out tilted by a degree or more)
                mk.Add(first, v0, Standard_False, Standard_True);
                if (scale == 0.0) mk.Add(last, v1, Standard_False, Standard_True);
            }
            {
                StageTimer st("pipe shell");
                mk.Build(progress());
            }
            check_cancelled();
            if (!mk.IsDone()) fail("the profiles cannot be joined along this path (the path may turn too sharply for the profiles)");
            if (!mk.MakeSolid()) fail("the joined surface cannot be closed into a solid");
            return mk.Shape();
        };
        auto pnt = [&](size_t i) { return gp_Pnt(marks[i], marks[i + 1], marks[i + 2]); };
        TopoDS_Shape result;
        for (size_t k = 0; k < wa.size(); ++k) {
            size_t m = 15 * k;
            size_t ia = (size_t)marks[m], ib = (size_t)marks[m + 1];
            if (ia >= wa.size() || ib >= wb.size()) fail("all profiles must have the same number of holes");
            TopoDS_Wire first = restart_wire(wa[ia], pnt(m + 2), pnt(m + 5));
            TopoDS_Wire last = restart_wire(wb[ib], pnt(m + 8), pnt(m + 11));
            TopoDS_Shape piece = pipe(first, last, marks[m + 14]);
            if (k == 0) result = piece;
            else result = cut_cancellable(result, piece, "the inner contours could not be subtracted");
        }
        return wrap(first_solid(result));
    });
}

std::unique_ptr<Sewer> new_sewer(double tol) { return std::make_unique<Sewer>(tol); }

void sewer_add(Sewer& sw, const Shape& sh) {
    guarded("sewer_add", [&] { sw.sew.Add(sh.s); return 0; });
}

std::shared_ptr<Shape> sewer_finish(Sewer& sw) {
    return guarded("sew_faces", [&] {
        check_cancelled();
        sw.sew.Perform(progress());
        check_cancelled();
        TopoDS_Shape sewn = sw.sew.SewedShape();
        if (sewn.IsNull()) fail("sewing produced nothing");
        TopoDS_Shell shell;
        if (sewn.ShapeType() == TopAbs_SHELL) shell = TopoDS::Shell(sewn);
        else {
            TopExp_Explorer ex(sewn, TopAbs_SHELL);
            if (!ex.More()) fail("faces do not form a shell");
            shell = TopoDS::Shell(ex.Current());
        }
        BRepBuilderAPI_MakeSolid ms(shell);
        if (!ms.IsDone()) fail("cannot make a solid from the shell");
        ShapeFix_Solid fix(ms.Solid());
        fix.Perform();
        return wrap(fix.Solid());
    });
}

MeshData mesh_shape(const Shape& sh, double linear, double angular) {
    return mesh_shape_regions(sh, linear, angular, 0.0, rust::Slice<const uint8_t>());
}

// The same on a private copy of the shape (made here, without its triangles): the meshing writes the triangles into the shape it is given, so a shape that other threads read or mesh (the
// display meshes of the window, a pull that is being calculated) is never meshed by the check of collisions or by the test whether two bodies are apart.
MeshData mesh_shape_private(const Shape& sh, double linear, double angular) {
    std::shared_ptr<Shape> copy = guarded_free("mesh_copy", [&] {
        BRepBuilderAPI_Copy c(sh.s, true, false);
        return wrap(c.Shape());
    });
    return mesh_shape_regions(*copy, linear, angular, 0.0, rust::Slice<const uint8_t>());
}

// The triangles alone, for asking whether points lie in the body (R4-1): on private copies, without the normals and the lines of the edges. A cancel, or `not_needed` (the address of a
// flag of the caller, 0: none) set by another thread, ends the call at once; the mesher then stops by itself in the background, at a face that takes it seconds too. With the angle
// VIEW_ANGLE these are the triangles of `mesh_shape`.
PointMesh mesh_points(const Shape& sh, double linear, double angular, size_t not_needed) {
    struct Flag {
        explicit Flag(size_t a) { t_not_needed = reinterpret_cast<const std::atomic<bool>*>(a); }
        ~Flag() { t_not_needed = nullptr; }
    } flag(not_needed);
    struct Made {
        std::vector<float> p;
        std::vector<uint32_t> i, f;
    };
    std::vector<TopoDS_Face> faces;
    for (int fi = 1; fi <= sh.faces.Extent(); ++fi) faces.push_back(TopoDS::Face(sh.faces.FindKey(fi)));
    const int most = g_threads.load() > 0 ? g_threads.load() : (int)std::thread::hardware_concurrency();
    auto made = run_cancellable<std::shared_ptr<Made>>("mesh_points", [faces, linear, angular, most] {
        // Every face by itself, on threads of its own: the pool of threads of the kernel is held by the boolean operation that runs meanwhile, and on one thread the mesh of a coil took
        // 14 s instead of 1.4 s. The points of an edge come from the edge alone, so the faces still meet; what is made does not depend on how many threads there are.
        std::vector<Made> parts(faces.size());
        std::atomic<size_t> next{0};
        std::atomic<bool> failed{false};
        const std::atomic<bool>* abandoned = t_abandoned;
        auto work = [&] {
            t_abandoned = abandoned;
            for (;;) {
                const size_t k = next.fetch_add(1);
                if (k >= faces.size() || failed.load() || (abandoned != nullptr && abandoned->load())) return;
                try {
                    guarded_free("mesh_points_face", [&] {
                        BRepBuilderAPI_Copy copy(faces[k], true, false);
                        const TopoDS_Face f = TopoDS::Face(copy.Shape());
                        IMeshTools_Parameters mp;
                        mp.Deflection = linear;
                        mp.Angle = angular;
                        mp.AngleInterior = angular;
                        mp.Relative = false;
                        mp.InParallel = false;
                        Handle(AbandonIndicator) ind = new AbandonIndicator();
                        ind->flag = abandoned;
                        run_mesher(f, mp, ind);
                        TopLoc_Location loc;
                        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(f, loc);
                        if (tri.IsNull()) return;
                        const bool rev = f.Orientation() == TopAbs_REVERSED;
                        const gp_Trsf tr = loc.Transformation();
                        Made& m = parts[k];
                        for (int i = 1; i <= tri->NbNodes(); ++i) {
                            gp_Pnt p = tri->Node(i).Transformed(tr);
                            m.p.push_back((float)p.X()); m.p.push_back((float)p.Y()); m.p.push_back((float)p.Z());
                        }
                        for (int t = 1; t <= tri->NbTriangles(); ++t) {
                            int a, b, d;
                            tri->Triangle(t).Get(a, b, d);
                            if (rev) std::swap(b, d);
                            m.i.push_back(a - 1); m.i.push_back(b - 1); m.i.push_back(d - 1);
                        }
                    });
                } catch (...) {
                    failed.store(true);
                }
            }
        };
        std::vector<std::thread> threads;
        for (int i = 1; i < std::min<int>(most, (int)faces.size()); ++i) threads.emplace_back(work);
        work();
        for (std::thread& t : threads) t.join();
        check_abandoned();
        if (failed.load()) fail("a face could not be meshed");
        auto all = std::make_shared<Made>();
        for (size_t k = 0; k < parts.size(); ++k) {
            const uint32_t base = (uint32_t)(all->p.size() / 3);
            all->p.insert(all->p.end(), parts[k].p.begin(), parts[k].p.end());
            for (uint32_t i : parts[k].i) all->i.push_back(base + i);
            all->f.insert(all->f.end(), parts[k].i.size() / 3, (uint32_t)k);
        }
        return all;
    });
    PointMesh out;
    if (!made) fail("no mesh");
    out.positions.reserve(made->p.size());
    for (float v : made->p) out.positions.push_back(v);
    out.indices.reserve(made->i.size());
    for (uint32_t v : made->i) out.indices.push_back(v);
    out.tri_face.reserve(made->f.size());
    for (uint32_t v : made->f) out.tri_face.push_back(v);
    return out;
}

// One byte per face: 0 for a flat one.
rust::Vec<uint8_t> curved_faces(const Shape& sh) {
    return guarded_free("curved_faces", [&] {
        rust::Vec<uint8_t> v;
        for (int i = 1; i <= sh.faces.Extent(); ++i) {
            BRepAdaptor_Surface sf(TopoDS::Face(sh.faces.FindKey(i)), false);
            v.push_back(sf.GetType() == GeomAbs_Plane ? 0 : 1);
        }
        return v;
    });
}

// Faces marked in `fine` (one byte per face) are triangulated with the deflection `linear`; the others are left out (the caller keeps the
// triangles it has of them), and so are the edges that border no fine face. An empty mask means all faces, with `linear`. (`min_size` is the shortest
// element the mesher may make, 0 for its default.)
MeshData mesh_shape_regions(const Shape& sh, double linear, double angular, double min_size, rust::Slice<const uint8_t> fine) {
    return guarded_free("mesh", [&] {
        // an indicator of its own: the shared one keeps the state of one run and meshing runs for many bodies at once
        Handle(CancelIndicator) ind = new CancelIndicator();
        ind->one_run = true;
        ind->time_up_here = t_time_up;
        BRepTools::Clean(sh.s);
        const bool partial = fine.size() > 0;
        auto is_fine = [&](int fi) { return !partial || (fi - 1 < (int)fine.size() && fine[fi - 1] != 0); };
        IMeshTools_Parameters mp;
        mp.Deflection = linear;
        mp.Angle = angular;
        // the boundary edges (the circles of a thin wire) get the fine angle; the interior of a face keeps the coarse one (rows along a long
        // swept face would otherwise be six times as many for no gain)
        mp.AngleInterior = std::max(angular, 0.5);
        mp.Relative = false;
        // the shortest element (0: the default of the mesher)
        if (min_size > 0.0) mp.MinSize = min_size;
        std::unique_lock<std::recursive_timed_mutex> pool;
        mp.InParallel = run_parallel() && !t_mesh_serial && pool_for_mesh(pool, 50, "view mesh");
        StageTimer st("mesh");
        int left = 0;
        if (!partial) {
            left = run_mesher(sh.s, mp, ind);
        } else {
            BRep_Builder bb;
            TopoDS_Compound comp;
            bb.MakeCompound(comp);
            for (int fi = 1; fi <= sh.faces.Extent(); ++fi) {
                if (is_fine(fi)) bb.Add(comp, sh.faces.FindKey(fi));
            }
            left = run_mesher(comp, mp, ind);
        }
        // a run that was stopped has left faces without triangles: it is not a mesh, whatever the flag says now
        if (ind->hit.load() || g_cancel.load()) fail("cancelled");
        MeshData m;
        for (int fi = 1; fi <= sh.faces.Extent(); ++fi) {
            m.face_fine.push_back(is_fine(fi) ? 1 : 0);
            if (!is_fine(fi)) continue;
            const TopoDS_Face& f = TopoDS::Face(sh.faces.FindKey(fi));
            TopLoc_Location loc;
            Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(f, loc);
            if (tri.IsNull()) continue;
            BRepLib_ToolTriangulatedShape::ComputeNormals(f, tri);
            const bool rev = f.Orientation() == TopAbs_REVERSED;
            const uint32_t base = (uint32_t)(m.positions.size() / 3);
            const gp_Trsf tr = loc.Transformation();
            for (int i = 1; i <= tri->NbNodes(); ++i) {
                gp_Pnt p = tri->Node(i).Transformed(tr);
                m.positions.push_back((float)p.X()); m.positions.push_back((float)p.Y()); m.positions.push_back((float)p.Z());
                gp_Dir n(0, 0, 1);
                if (tri->HasNormals()) n = tri->Normal(i);
                n.Transform(tr);
                if (rev) n.Reverse();
                m.normals.push_back((float)n.X()); m.normals.push_back((float)n.Y()); m.normals.push_back((float)n.Z());
            }
            for (int t = 1; t <= tri->NbTriangles(); ++t) {
                int a, b, c;
                tri->Triangle(t).Get(a, b, c);
                if (rev) std::swap(b, c);
                m.indices.push_back(base + a - 1); m.indices.push_back(base + b - 1); m.indices.push_back(base + c - 1);
                m.tri_face.push_back((uint32_t)(fi - 1));
            }
        }
        uint32_t npts = 0;
        TopTools_IndexedDataMapOfShapeListOfShape e2f;
        TopExp::MapShapesAndAncestors(sh.s, TopAbs_EDGE, TopAbs_FACE, e2f);
        auto face_normal = [](const TopoDS_Edge& e, const TopoDS_Face& f, gp_Dir& out) {
            try {
                double a, b;
                Handle(Geom2d_Curve) pc = BRep_Tool::CurveOnSurface(e, f, a, b);
                if (pc.IsNull()) return false;
                gp_Pnt2d uv = pc->Value(0.5 * (a + b));
                BRepAdaptor_Surface sf(f);
                gp_Pnt p; gp_Vec du, dv;
                sf.D1(uv.X(), uv.Y(), p, du, dv);
                gp_Vec n = du.Crossed(dv);
                if (n.Magnitude() < 1e-12) return false;
                if (f.Orientation() == TopAbs_REVERSED) n.Reverse();
                out = gp_Dir(n);
                return true;
            } catch (...) { return false; }
        };
        for (int ei = 1; ei <= sh.edges.Extent(); ++ei) {
            const TopoDS_Edge& e = TopoDS::Edge(sh.edges.FindKey(ei));
            if (BRep_Tool::Degenerated(e)) continue;
            if (partial) {
                bool any = false;
                int ie0 = e2f.FindIndex(e);
                if (ie0 > 0) {
                    for (const TopoDS_Shape& f : e2f.FindFromIndex(ie0)) {
                        int fi = sh.faces.FindIndex(f);
                        if (fi > 0 && is_fine(fi)) any = true;
                    }
                }
                if (!any) continue;
            }
            {
                uint8_t smooth = 0;
                int ie = e2f.FindIndex(e);
                if (ie > 0) {
                    std::vector<TopoDS_Face> fs;
                    for (const TopoDS_Shape& f : e2f.FindFromIndex(ie)) fs.push_back(TopoDS::Face(f));
                    if (fs.size() == 1) smooth = 1;  // the seam of a periodic face
                    else if (fs.size() == 2) {
                        gp_Dir n1, n2;
                        if (face_normal(e, fs[0], n1) && face_normal(e, fs[1], n2) && n1.Dot(n2) > std::cos(2.0 * M_PI / 180.0)) smooth = 1;
                    }
                }
                m.edge_smooth.push_back(smooth);
            }
            BRepAdaptor_Curve c(e);
            GCPnts_TangentialDeflection tg(c, angular, linear);
            m.edge_offsets.push_back(npts);
            m.edge_ids.push_back((uint32_t)(ei - 1));
            for (int i = 1; i <= tg.NbPoints(); ++i) {
                gp_Pnt p = tg.Value(i);
                m.edge_points.push_back((float)p.X()); m.edge_points.push_back((float)p.Y()); m.edge_points.push_back((float)p.Z());
                ++npts;
            }
        }
        m.edge_offsets.push_back(npts);
        return m;
    });
}

// "name:ms;name:ms" of the stages since the last call (this thread), then clears the list.
rust::String take_stages() {
    std::string s;
    for (auto& p : g_stages) s += p.first + ":" + std::to_string(p.second) + ";";
    g_stages.clear();
    return rust::String(s);
}

void set_cancel(bool on) noexcept { g_cancel.store(on); }

// D177: the job that runs now is given up (the window stopped waiting for it). Its thread finishes the native call it is in and every call after it fails as cancelled;
// the algorithm it runs is told to stop at its next check; the calls of the jobs after it take a new lock and a new pool, so they do not wait for it.
void abandon_running() {
    g_epoch.fetch_add(1);
    {
        std::lock_guard<std::mutex> l(g_indicator_mx);
        g_indicator->stopped.store(true);
        g_indicator = new CancelIndicator();
    }
    // the old lock and pool stay held by the thread that was given up (and are not freed: it unlocks them when its call returns)
    g_lock_ptr.store(new std::recursive_timed_mutex());
    g_pool_ptr.store(new std::recursive_timed_mutex());
    g_cancel.store(false);
    g_hit.store(false);
    g_call_time_up.store(nullptr);
}

void set_time_up(size_t flag) noexcept { t_time_up = reinterpret_cast<const std::atomic<bool>*>(flag); }

void job_begin() noexcept { t_epoch = g_epoch.load(); }
bool cancel_requested() noexcept { return g_cancel.load() || time_up(); }

rust::Vec<double> take_thread_stats() {
    rust::Vec<double> v;
    v.push_back(t_stats.calls);
    v.push_back(t_stats.wait_ms);
    v.push_back(t_stats.run_ms);
    v.push_back(t_stats.worst_ms);
    t_stats = ThreadStats();
    return v;
}

rust::String take_thread_worst() {
    std::vector<std::pair<std::string, std::pair<int, double>>> v(t_stats.by_name.begin(), t_stats.by_name.end());
    std::sort(v.begin(), v.end(), [](const auto& a, const auto& b) { return a.second.second > b.second.second; });
    std::string out = t_stats.worst;
    for (size_t i = 0; i < v.size() && i < 3; ++i) {
        char buf[160];
        std::snprintf(buf, sizeof buf, "%s%s x%d %.1f ms", i == 0 ? " | by name: " : ", ", v[i].first.c_str(), v[i].second.first, v[i].second.second);
        out += buf;
    }
    return rust::String(out);
}

static TopoDS_Shape measure_part(const Shape& sh, uint32_t kind, uint32_t index, const std::array<double, 3>& p) {
    if (kind == 0) return BRepBuilderAPI_MakeVertex(gp_Pnt(p[0], p[1], p[2]));
    if (kind == 1) return edge_at(sh, index);
    return face_at(sh, index);
}

// Shortest distance between two parts (a point, an edge or a face of a shape): distance, the nearest point on a, on b.
rust::Vec<double> shape_distance(const Shape& a, std::array<uint32_t, 2> ka, std::array<double, 3> pa, const Shape& b, std::array<uint32_t, 2> kb, std::array<double, 3> pb) {
    return guarded("shape_distance", [&] {
        TopoDS_Shape sa = measure_part(a, ka[0], ka[1], pa), sb = measure_part(b, kb[0], kb[1], pb);
        BRepExtrema_DistShapeShape d(sa, sb);
        if (!d.IsDone() || d.NbSolution() < 1) fail("the distance could not be measured");
        rust::Vec<double> out;
        out.push_back(d.Value());
        gp_Pnt p1 = d.PointOnShape1(1), p2 = d.PointOnShape2(1);
        for (double v : {p1.X(), p1.Y(), p1.Z(), p2.X(), p2.Y(), p2.Z()}) out.push_back(v);
        return out;
    });
}

// Why a shape is not a valid solid, as a number for the message: 0 nothing is wrong, 1 nothing is left (no solid), 2 the surface is not closed, 3 a face or its outline cuts through itself,
// 4 a face is turned the wrong way (a body inside out), 5 something else.
double progress_fraction() noexcept { return progress_fraction_now(); }

int32_t check_reason(const Shape& sh) {
    try {
        KernelLock lock;
        if (sh.s.IsNull()) return 1;
        int solids = 0;
        for (TopExp_Explorer ex(sh.s, TopAbs_SOLID); ex.More(); ex.Next()) solids++;
        if (solids == 0) return 1;
        PoolUse pool;
        BRepCheck_Analyzer an(sh.s, /*GeomControls=*/false, /*isParallel=*/true);
        if (an.IsValid()) return 0;
        bool open = false, cuts = false, turned = false;
        const TopAbs_ShapeEnum kinds[] = {TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID};
        for (TopAbs_ShapeEnum kind : kinds) {
            TopTools_IndexedMapOfShape m;
            TopExp::MapShapes(sh.s, kind, m);
            for (int i = 1; i <= m.Extent(); ++i) {
                Handle(BRepCheck_Result) r = an.Result(m(i));
                if (r.IsNull()) continue;
                for (BRepCheck_ListOfStatus::Iterator it(r->Status()); it.More(); it.Next()) {
                    switch (it.Value()) {
                        case BRepCheck_NotClosed:
                        case BRepCheck_NotConnected:
                        case BRepCheck_FreeEdge:
                            open = true;
                            break;
                        case BRepCheck_SelfIntersectingWire:
                        case BRepCheck_IntersectingWires:
                        case BRepCheck_InvalidMultiConnexity:
                            cuts = true;
                            break;
                        case BRepCheck_BadOrientation:
                        case BRepCheck_BadOrientationOfSubshape:
                        case BRepCheck_UnorientableShape:
                        case BRepCheck_EnclosedRegion:
                            turned = true;
                            break;
                        default:
                            break;
                    }
                }
            }
        }
        return cuts ? 3 : open ? 2 : turned ? 4 : 5;
    } catch (...) {
        return 5;
    }
}

bool check_shape(const Shape& sh) {
    try {
        KernelLock lock;
        StageTimer st("validity check");
        PoolUse pool;
        BRepCheck_Analyzer an(sh.s, /*GeomControls=*/false, /*isParallel=*/true);
        const bool ok = an.IsValid();
        if (!ok && std::getenv("ROLIDIUM_DEBUG_CONVERT")) {
            // what is wrong, by kind of sub-shape and status (BRepCheck_Status numbers), for the diagnosis of a conversion
            const TopAbs_ShapeEnum kinds[] = {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID};
            const char* names[] = {"vertex", "edge", "wire", "face", "shell", "solid"};
            for (int k = 0; k < 6; ++k) {
                TopTools_IndexedMapOfShape m;
                TopExp::MapShapes(sh.s, kinds[k], m);
                std::map<int, int> counts;
                for (int i = 1; i <= m.Extent(); ++i) {
                    Handle(BRepCheck_Result) r = an.Result(m(i));
                    if (r.IsNull()) continue;
                    for (BRepCheck_ListOfStatus::Iterator it(r->Status()); it.More(); it.Next()) {
                        if (it.Value() != BRepCheck_NoError) counts[(int)it.Value()]++;
                    }
                }
                for (auto& kv : counts) std::fprintf(stderr, "  check: %s status %d x %d\n", names[k], kv.first, kv.second);
            }
        }
        return ok;
    } catch (...) {
        return false;
    }
}

// The smallest radius of curvature of every face (the order of the faces of the shape), sampled on a grid of the face: how fine the mesh of
// the face must be to stay close to it (a thread of a 1 mm wire along a helix of 20 mm has 0.5, a plane has none: 1e9).
rust::Vec<double> face_scales(const Shape& sh) {
    return guarded_free("face_scales", [&] {
        rust::Vec<double> out;
        for (int fi = 1; fi <= sh.faces.Extent(); ++fi) {
            const TopoDS_Face& f = TopoDS::Face(sh.faces.FindKey(fi));
            double scale = 1e9;
            try {
                BRepAdaptor_Surface sf(f);
                if (sf.GetType() != GeomAbs_Plane) {
                    double u0, u1, v0, v1;
                    BRepTools::UVBounds(f, u0, u1, v0, v1);
                    if (u1 - u0 > 1e6) u1 = u0 + 1e6;
                    if (v1 - v0 > 1e6) v1 = v0 + 1e6;
                    BRepLProp_SLProps lp(sf, 2, 1e-7);
                    // an analytic round face has one radius (or a few): one sample, the others a small grid
                    const GeomAbs_SurfaceType ty = sf.GetType();
                    const int N = (ty == GeomAbs_Cylinder || ty == GeomAbs_Sphere) ? 0 : 4;
                    for (int i = 0; i <= N; ++i) {
                        for (int j = 0; j <= N; ++j) {
                            const double fu = N ? double(i) / N : 0.5, fv = N ? double(j) / N : 0.5;
                            lp.SetParameters(u0 + (u1 - u0) * fu, v0 + (v1 - v0) * fv);
                            if (!lp.IsCurvatureDefined()) continue;
                            double k = std::max(std::abs(lp.MaxCurvature()), std::abs(lp.MinCurvature()));
                            if (k > 1e-9) scale = std::min(scale, 1.0 / k);
                        }
                    }
                }
            } catch (...) {}
            out.push_back(scale);
        }
        return out;
    });
}

// Bounding box only: min x y z, max x y z (the same box props() gives).
rust::Vec<double> bounds_of(const Shape& sh) {
    return guarded_free("bounds", [&] {
        rust::Vec<double> out;
        Bnd_Box bb;
        BRepBndLib::AddOptimal(sh.s, bb, false, false);
        if (bb.IsVoid()) fail("the shape has no extent");
        double x0, y0, z0, x1, y1, z1;
        bb.Get(x0, y0, z0, x1, y1, z1);
        for (double v : {x0, y0, z0, x1, y1, z1}) out.push_back(v);
        return out;
    });
}

// Smallest distance between two solids: 0 when they touch, overlap or one lies inside the other.
double solid_distance(const Shape& a, const Shape& b) {
    return guarded("solid_distance", [&] {
        BRepExtrema_DistShapeShape d(a.s, b.s);
        d.Perform(progress());
        check_cancelled();
        if (!d.IsDone()) fail("the distance of the bodies cannot be found");
        double v = d.Value();
        if (v < 1e-7) return 0.0;
        TopExp_Explorer ea(a.s, TopAbs_VERTEX), eb(b.s, TopAbs_VERTEX);
        if (eb.More() && BRepClass3d_SolidClassifier(a.s, BRep_Tool::Pnt(TopoDS::Vertex(eb.Current())), 1e-6).State() == TopAbs_IN) return 0.0;
        if (ea.More() && BRepClass3d_SolidClassifier(b.s, BRep_Tool::Pnt(TopoDS::Vertex(ea.Current())), 1e-6).State() == TopAbs_IN) return 0.0;
        return v;
    });
}

// What two solids share where they touch (D172), measured: [the distance of the solids, the gap of the faces that lie on each other (for one face the largest distance from the other solid
// of its points that lie within `within` of it, and over all such faces the SMALLEST of these; -1 when no face of the one lies on a face of the other), the same for the edges (-1 when no
// edge lies on the other)]. The points are taken inside every
// face (a grid that is not symmetric, so that it does not fall on a line of the face where an edge of the other could lie) and inside every edge, of both solids, and measured against the
// faces of the other one; a face counts when at least two of its points lie within `within`.
rust::Vec<double> contact_of(const Shape& a, const Shape& b, double within) {
    return guarded("contact_of", [&] {
        rust::Vec<double> out;
        BRepExtrema_DistShapeShape whole(a.s, b.s);
        whole.Perform(progress());
        check_cancelled();
        if (!whole.IsDone()) fail("the distance of the bodies cannot be found");
        double dist = whole.Value();
        out.push_back(dist);
        double face_gap = -1.0, edge_gap = -1.0;
        if (dist <= within) {
            auto faces_of = [](const TopoDS_Shape& s) {
                BRep_Builder bb;
                TopoDS_Compound c;
                bb.MakeCompound(c);
                for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) bb.Add(c, ex.Current());
                return c;
            };
            Bnd_Box ba, bbx;
            BRepBndLib::Add(a.s, ba);
            BRepBndLib::Add(b.s, bbx);
            ba.Enlarge(within);
            bbx.Enlarge(within);
            auto measure = [&](const TopoDS_Shape& from, const TopoDS_Shape& other, const Bnd_Box& other_box) {
                TopoDS_Compound target = faces_of(other);
                auto dist_to = [&](const gp_Pnt& p) {
                    if (other_box.IsOut(p)) return 1e30;
                    BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(p).Vertex(), target);
                    return d.IsDone() ? d.Value() : 1e30;
                };
                const int n = 5;
                int budget = 4000;
                for (TopExp_Explorer ex(from, TopAbs_FACE); ex.More() && budget > 0; ex.Next()) {
                    check_cancelled();
                    TopoDS_Face f = TopoDS::Face(ex.Current());
                    Bnd_Box fb;
                    BRepBndLib::Add(f, fb);
                    if (fb.IsOut(other_box)) continue;
                    double u0, u1, v0, v1;
                    BRepTools::UVBounds(f, u0, u1, v0, v1);
                    BRepAdaptor_Surface surf(f);
                    BRepTopAdaptor_FClass2d cls(f, 1e-9);
                    int hits = 0;
                    double worst = 0.0;
                    for (int i = 0; i < n; ++i) {
                        for (int j = 0; j < n; ++j) {
                            double su = (i + 0.37 + 0.11 * j) / (n + 0.2), sv = (j + 0.61 - 0.07 * i) / (n + 0.2);
                            gp_Pnt2d uv(u0 + (u1 - u0) * su, v0 + (v1 - v0) * sv);
                            if (cls.Perform(uv) != TopAbs_IN) continue;
                            --budget;
                            double d = dist_to(surf.Value(uv.X(), uv.Y()));
                            if (d <= within) {
                                ++hits;
                                worst = std::max(worst, d);
                            }
                        }
                    }
                    if (hits >= 2 && (face_gap < 0 || worst < face_gap)) face_gap = worst;
                }
                for (TopExp_Explorer ex(from, TopAbs_EDGE); ex.More() && budget > 0; ex.Next()) {
                    check_cancelled();
                    TopoDS_Edge e = TopoDS::Edge(ex.Current());
                    if (BRep_Tool::Degenerated(e)) continue;
                    BRepAdaptor_Curve c(e);
                    int hits = 0;
                    double worst = 0.0;
                    for (int i = 1; i < 8; ++i) {
                        --budget;
                        double t = c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * (i + 0.29) / 8.6;
                        double d = dist_to(c.Value(t));
                        if (d <= within) {
                            ++hits;
                            worst = std::max(worst, d);
                        }
                    }
                    if (hits >= 2 && (edge_gap < 0 || worst < edge_gap)) edge_gap = worst;
                }
            };
            measure(b.s, a.s, ba);
            measure(a.s, b.s, bbx);
        }
        out.push_back(face_gap);
        out.push_back(edge_gap);
        return out;
    });
}

// The relation of two solids for the check of collisions: [distance (0 when they touch, overlap or one lies in the other), the volume they share (only when the distance is 0)].
// It works on private copies of both shapes (made here, without the triangles), so many pairs can be measured at the same moment on many threads, whatever else other threads do with the
// shared data of the bodies; it takes no lock.
// The volume that two shapes share, or -1 when the kernel cannot work it out (the calculation of the common part fails with every tolerance that is tried): the caller must not take a failure
// for "they share nothing". The exact calculation first; when it fails, again with a small tolerance (surfaces of splines that lie almost on each other).
static double common_volume(const TopoDS_Shape& a, const TopoDS_Shape& b) {
    // copies: the shapes given are bodies of the document (see copied)
    auto [sa, sb] = copied_pair(a, b);
    for (double fuzzy : {0.0, 1e-5, 1e-4, 1e-3}) {
        check_cancelled();
        BRepAlgoAPI_Common alg;
        TopTools_ListOfShape args, tools;
        args.Append(sa);
        tools.Append(sb);
        alg.SetArguments(args);
        alg.SetTools(tools);
        alg.SetRunParallel(false);
        if (fuzzy > 0.0) alg.SetFuzzyValue(fuzzy);
        try {
            alg.Build(progress());
        } catch (const Standard_Failure&) {
            check_cancelled();
            continue;
        }
        check_cancelled();
        if (alg.IsDone() && !alg.HasErrors() && !alg.Shape().IsNull()) {
            GProp_GProps g;
            volume_props(alg.Shape(), g);
            return std::max(g.Mass(), 0.0);
        }
    }
    return -1.0;
}

rust::Vec<double> pair_relation(const Shape& a, const Shape& b, bool want_shared) {
    return guarded_free("pair_relation", [&] {
        check_cancelled();
        BRepBuilderAPI_Copy ca(a.s, true, false), cb(b.s, true, false);
        TopoDS_Shape sa = ca.Shape(), sb = cb.Shape();
        BRepExtrema_DistShapeShape d(sa, sb);
        d.Perform(progress());
        check_cancelled();
        if (!d.IsDone()) fail("the distance of the bodies cannot be found");
        double v = d.Value();
        if (v < 1e-7) v = 0.0;
        if (v > 0.0) {
            TopExp_Explorer ea(sa, TopAbs_VERTEX), eb(sb, TopAbs_VERTEX);
            if (eb.More() && BRepClass3d_SolidClassifier(sa, BRep_Tool::Pnt(TopoDS::Vertex(eb.Current())), 1e-6).State() == TopAbs_IN) v = 0.0;
            else if (ea.More() && BRepClass3d_SolidClassifier(sb, BRep_Tool::Pnt(TopoDS::Vertex(ea.Current())), 1e-6).State() == TopAbs_IN) v = 0.0;
        }
        rust::Vec<double> out;
        out.push_back(v);
        double shared = 0.0;
        if (v == 0.0 && want_shared) shared = common_volume(sa, sb);
        out.push_back(shared);
        return out;
    });
}

// The volume that two solids share, without the distance (the check of collisions has found by the meshes that they cut through each other or lie one in the other). Private copies, no lock.
// -1 when the kernel cannot work it out.
double pair_shared(const Shape& a, const Shape& b) {
    return guarded_free("pair_shared", [&] {
        check_cancelled();
        auto t0 = std::chrono::steady_clock::now();
        BRepBuilderAPI_Copy ca(a.s, true, false), cb(b.s, true, false);
        TopoDS_Shape sa = ca.Shape(), sb = cb.Shape();
        if (std::getenv("ROLIDIUM_COLLISION_LOG")) fprintf(stderr, "pair_shared: copy %.0f ms\n", std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count());
        return common_volume(sa, sb);
    });
}

// The moments of a slab of the body: the body cut by two parallel planes `thickness` apart, symmetric about the plane through `o` with the normal `n`. Gives the volume, the centre of mass and the moments of
// inertia (density 1) about the six axes through the centre of mass: x, y, z and the diagonals y+z, z+x, x+y. The integrals of the faces are exact for planes, cylinders and the other analytic surfaces.
// From them the area and the second moments of the cross section are found (`Solid::section_inertia`).
rust::Vec<double> section_inertia(const Shape& sh, std::array<double, 3> o, std::array<double, 3> n, double thickness) {
    return guarded("section_inertia", [&] {
        check_cancelled();
        gp_Dir dir(n[0], n[1], n[2]);
        gp_Ax2 ax(gp_Pnt(o[0], o[1], o[2]), dir);
        const double big = 1.0e5;
        gp_Vec shift = gp_Vec(ax.XDirection()) * (-big / 2) + gp_Vec(ax.YDirection()) * (-big / 2) + gp_Vec(dir) * (-thickness / 2);
        gp_Pnt corner(o[0] + shift.X(), o[1] + shift.Y(), o[2] + shift.Z());
        BRepPrimAPI_MakeBox mk(gp_Ax2(corner, dir, ax.XDirection()), big, big, thickness);
        BRepAlgoAPI_Common alg;
        TopTools_ListOfShape args, tools;
        args.Append(copied(sh.s));
        tools.Append(mk.Shape());
        alg.SetArguments(args);
        alg.SetTools(tools);
        alg.SetRunParallel(false);
        alg.Build(progress());
        check_cancelled();
        if (!alg.IsDone() || alg.HasErrors() || alg.Shape().IsNull()) fail("section: the slab of the body could not be made");
        GProp_GProps g;
        volume_props(alg.Shape(), g);
        rust::Vec<double> out;
        gp_Pnt c = g.CentreOfMass();
        out.push_back(g.Mass());
        out.push_back(c.X());
        out.push_back(c.Y());
        out.push_back(c.Z());
        const double r2 = std::sqrt(0.5);
        const gp_Dir axes[6] = {gp_Dir(1, 0, 0), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1), gp_Dir(0, r2, r2), gp_Dir(r2, 0, r2), gp_Dir(r2, r2, 0)};
        for (const gp_Dir& d : axes) out.push_back(g.MomentOfInertia(gp_Ax1(c, d)));
        return out;
    });
}

rust::String shape_diag(const Shape& sh) {
    return guarded("shape_diag", [&] {
        double te = 0, tv = 0, tf = 0;
        for (int i = 1; i <= sh.edges.Extent(); ++i) te = std::max(te, BRep_Tool::Tolerance(TopoDS::Edge(sh.edges.FindKey(i))));
        for (TopExp_Explorer ex(sh.s, TopAbs_VERTEX); ex.More(); ex.Next()) tv = std::max(tv, BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
        for (int i = 1; i <= sh.faces.Extent(); ++i) tf = std::max(tf, BRep_Tool::Tolerance(TopoDS::Face(sh.faces.FindKey(i))));
        int nsol = 0, nsh = 0;
        for (TopExp_Explorer ex(sh.s, TopAbs_SOLID); ex.More(); ex.Next()) ++nsol;
        for (TopExp_Explorer ex(sh.s, TopAbs_SHELL); ex.More(); ex.Next()) ++nsh;
        std::ostringstream o;
        o << "solids " << nsol << " shells " << nsh << " type " << (int)sh.s.ShapeType() << " orient " << (int)sh.s.Orientation()
          << " tol edge " << te << " vertex " << tv << " face " << tf;
        return rust::String(o.str());
    });
}

double volume_of(const Shape& sh) {
    return guarded("volume", [&] {
        check_cancelled();
        TopoDS_Shape s = sh.s;
        return run_cancellable<double>("volume_integral", [s] {
            GProp_GProps v;
            volume_props(s, v);
            return v.Mass();
        });
    });
}

Props props(const Shape& sh) {
    return guarded("props", [&] {
        Props p{};
        GProp_GProps v, s;
        bool tri = false;
        TopoDS_Shape whole = measurable(sh.s, tri);
        if (tri) {
            triangle_volume(whole, v);
            BRepGProp::SurfaceProperties(whole, s, Standard_False, Standard_True);
        } else {
            BRepGProp::VolumeProperties(whole, v);
            BRepGProp::SurfaceProperties(whole, s);
        }
        p.volume = v.Mass();
        p.area = s.Mass();
        gp_Pnt c = v.CentreOfMass();
        p.centroid = {c.X(), c.Y(), c.Z()};
        Bnd_Box bb;
        BRepBndLib::AddOptimal(sh.s, bb, false, false);
        if (!bb.IsVoid()) {
            double x0, y0, z0, x1, y1, z1;
            bb.Get(x0, y0, z0, x1, y1, z1);
            p.min = {x0, y0, z0};
            p.max = {x1, y1, z1};
        }
        return p;
    });
}

rust::Vec<double> section_plane(const Shape& sh, std::array<double, 3> o, std::array<double, 3> n, double tol) {
    return guarded("section", [&] {
        check_cancelled();
        gp_Pln pl(gp_Pnt(o[0], o[1], o[2]), gp_Dir(n[0], n[1], n[2]));
        BRepAlgoAPI_Section sec(copied(sh.s), pl, false);
        sec.Build(progress());
        check_cancelled();
        if (!sec.IsDone() || sec.HasErrors()) fail("section failed");
        rust::Vec<double> out;
        for (TopExp_Explorer ex(sec.Shape(), TopAbs_EDGE); ex.More(); ex.Next()) {
            const TopoDS_Edge& e = TopoDS::Edge(ex.Current());
            BRepAdaptor_Curve c(e);
            double u0 = c.FirstParameter(), u1 = c.LastParameter();
            auto push3 = [&](gp_Pnt p) { out.push_back(p.X()); out.push_back(p.Y()); out.push_back(p.Z()); };
            if (c.GetType() == GeomAbs_Line) {
                out.push_back(1); push3(c.Value(u0)); push3(c.Value(u1));
            } else if (c.GetType() == GeomAbs_Circle) {
                bool full = std::abs((u1 - u0) - 2 * M_PI) < 1e-7;
                if (full) {
                    gp_Circ ci = c.Circle();
                    out.push_back(3); push3(ci.Location());
                    gp_Dir d = ci.Axis().Direction();
                    out.push_back(d.X()); out.push_back(d.Y()); out.push_back(d.Z());
                    out.push_back(ci.Radius());
                } else {
                    out.push_back(2); push3(c.Value(u0)); push3(c.Value(0.5 * (u0 + u1))); push3(c.Value(u1));
                }
            } else {
                // Other curves: polyline approximation (arc fitting arrives with the laser phase).
                GCPnts_TangentialDeflection tg(c, 0.1, tol);
                for (int i = 1; i < tg.NbPoints(); ++i) {
                    out.push_back(1); push3(tg.Value(i)); push3(tg.Value(i + 1));
                }
            }
        }
        return out;
    });
}

rust::Vec<uint8_t> write_step(const Shape& sh) {
    return guarded("write_step", [&] {
        STEPControl_Writer w;
        if (w.Transfer(sh.s, STEPControl_AsIs, true, progress()) != IFSelect_RetDone) { check_cancelled(); fail("STEP transfer failed"); }
        std::ostringstream os;
        if (w.WriteStream(os) != IFSelect_RetDone) fail("STEP write failed");
        std::string s = os.str();
        rust::Vec<uint8_t> out;
        out.reserve(s.size());
        for (char ch : s) out.push_back((uint8_t)ch);
        return out;
    });
}

std::shared_ptr<Shape> read_step(rust::Slice<const uint8_t> data) {
    return guarded("read_step", [&] {
        std::istringstream is(std::string((const char*)data.data(), data.size()));
        STEPControl_Reader r;
        if (r.ReadStream("memory.step", is) != IFSelect_RetDone) fail("not a readable STEP file");
        if (r.TransferRoots() <= 0) fail("STEP file contains no transferable shapes");
        return wrap(r.OneShape());
    });
}

std::unique_ptr<StepWriter> new_step_writer() { return std::make_unique<StepWriter>(); }

void step_writer_add(StepWriter& w, const Shape& sh) {
    guarded("step_writer_add", [&] {
        if (w.w.Transfer(sh.s, STEPControl_AsIs, true, progress()) != IFSelect_RetDone) { check_cancelled(); fail("STEP transfer failed"); }
        w.count++;
        return 0;
    });
}

// Like step_writer_add, and the name is written as the name of the solid (MANIFOLD_SOLID_BREP).
void step_writer_add_named(StepWriter& w, const Shape& sh, rust::Str name) {
    step_writer_add(w, sh);
    try {
        Handle(Transfer_FinderProcess) fp = w.w.WS()->TransferWriter()->FinderProcess();
        // the shape itself and the solids inside it (a body that is wrapped in a compound is read back as its solid)
        auto set_name = [&](const TopoDS_Shape& t) {
            Handle(TransferBRep_ShapeMapper) m = TransferBRep::ShapeMapper(fp, t);
            Handle(Standard_Transient) ent;
            if (!m.IsNull() && fp->FindTypedTransient(m, STANDARD_TYPE(StepRepr_RepresentationItem), ent)) {
                Handle(StepRepr_RepresentationItem) item = Handle(StepRepr_RepresentationItem)::DownCast(ent);
                if (!item.IsNull()) item->SetName(new TCollection_HAsciiString(std::string(name).c_str()));
            }
        };
        set_name(sh.s);
        if (sh.s.ShapeType() != TopAbs_SOLID) {
            for (TopExp_Explorer ex(sh.s, TopAbs_SOLID); ex.More(); ex.Next()) set_name(ex.Current());
        }
    } catch (...) {}
}

// The names of the solids of a STEP file, in the order of solid_at ("" where the file has none).
rust::Vec<rust::String> read_step_names(rust::Slice<const uint8_t> data) {
    return guarded("read_step_names", [&] {
        std::istringstream is(std::string((const char*)data.data(), data.size()));
        STEPControl_Reader r;
        if (r.ReadStream("memory.step", is) != IFSelect_RetDone) fail("not a readable STEP file");
        if (r.TransferRoots() <= 0) fail("STEP file contains no transferable shapes");
        TopoDS_Shape all = r.OneShape();
        rust::Vec<rust::String> out;
        for (TopExp_Explorer ex(all, TopAbs_SOLID); ex.More(); ex.Next()) {
            std::string nm;
            try {
                Handle(Standard_Transient) e = r.WS()->TransferReader()->EntityFromShapeResult(ex.Current(), 1);
                Handle(StepRepr_RepresentationItem) item = Handle(StepRepr_RepresentationItem)::DownCast(e);
                if (!item.IsNull() && !item->Name().IsNull()) nm = item->Name()->ToCString();
            } catch (...) {}
            out.push_back(rust::String(nm));
        }
        return out;
    });
}

rust::Vec<uint8_t> step_writer_finish(StepWriter& w) {
    return guarded("step_writer_finish", [&] {
        if (w.count == 0) fail("nothing to write");
        std::ostringstream os;
        if (w.w.WriteStream(os) != IFSelect_RetDone) fail("STEP write failed");
        std::string s = os.str();
        rust::Vec<uint8_t> out;
        out.reserve(s.size());
        for (char ch : s) out.push_back((uint8_t)ch);
        return out;
    });
}

rust::Vec<uint8_t> write_brep(const Shape& sh) {
    return guarded_free("write_brep", [&] {
        std::ostringstream os;
        BinTools::Write(sh.s, os, false, false, BinTools_FormatVersion_CURRENT);  // no triangulation: the file does not carry display meshes, and the writer does not touch what a mesher may be changing
        std::string s = os.str();
        rust::Vec<uint8_t> out;
        out.reserve(s.size());
        for (char ch : s) out.push_back((uint8_t)ch);
        return out;
    });
}

std::shared_ptr<Shape> read_brep(rust::Slice<const uint8_t> data) {
    return guarded_free("read_brep", [&] {
        std::istringstream is(std::string((const char*)data.data(), data.size()));
        TopoDS_Shape s;
        BinTools::Read(s, is);
        return wrap(s);
    });
}

}  // namespace rol

namespace rol {

// How many threads one parallel job of Open CASCADE may take from its pool. The pool itself is never resized (that is refused while it works),
// only the number a single job locks is set, which is a plain number and safe at any time.
// The file the journal lines go to (the log of the program), and one line of it; the line the Rust side writes before a heavy operation also becomes the
// context that a crash inside the operation reports.
void journal_path(rust::Str path) {
    std::lock_guard<std::mutex> lk(g_journal_mutex);
    g_journal_path = std::string(path);
}
void journal_line(rust::Str line, bool context) {
    std::string l(line);
    if (context) std::snprintf(t_context, sizeof t_context, "%s", l.c_str());
    journal_append(l);
}
int32_t crash_count() noexcept { return g_crashes.load(); }
static volatile int g_sink = 0;
// Only for the tests: a deliberate fault inside a guarded call (0 a null write, 1 an endless recursion, 2 a division by zero, 3 an abort).
void provoke_fault(int32_t kind) {
    // 10, 11, 12: an exception thrown outside a guard (an error of Open CASCADE, an exception of no known kind, no memory): the border of the bridge (the
    // `trycatch` of bridge.h) turns each into an error of the call (D178)
    if (kind == 10) throw Standard_Failure("a test failure outside a guard");
    if (kind == 11) throw 42;
    if (kind == 12) throw std::bad_alloc();
    // 1000 + n: the n-th look of a calculation at the cancel flag finds a cancel, the ones after it find none (0: no such look any more)
    if (kind >= 1000) {
        g_cancel_at_look.store(kind - 1000);
        return;
    }
    guarded("provoke_fault", [&] {
        volatile int* nothing = nullptr;
        volatile int zero = 0;
        switch (kind) {
            case 0: *nothing = 1; break;
            case 1: {
                struct R { static int go(int n) { volatile char pad[512]; pad[0] = (char)n; return go(n + 1) + pad[0]; } };
                R::go(0);
                break;
            }
            case 2: {
                // an integer division by zero; some compilers drop the division when its result is not used, so the result is stored where it is seen
                volatile int num = 7;
                volatile int out = num / zero;
                g_sink = out;
                break;
            }
            // a calculation that never returns and looks at nothing, holding the lock and a processor at full load (R3-6b)
            case 9: for (;;) g_sink = g_sink + 1;
            default: std::abort();
        }
    });
}

uint64_t shape_uid(const Shape& sh) noexcept { return sh.uid; }
void set_ui_thread() noexcept { t_ui_thread = true; }
void set_time_limit(double seconds) noexcept { t_limit_s = seconds; }
bool job_abandoned() noexcept { return thread_abandoned(); }
uint64_t refused_calls() noexcept { return t_refused; }
rust::Vec<double> thread_settings() {
    rust::Vec<double> v;
    v.push_back(t_fuzzy);
    v.push_back(t_glue);
    v.push_back(g_threads.load());
    v.push_back(t_limit_s);
    return v;
}

void set_mesh_serial(bool on) noexcept { t_mesh_serial = on; }
void set_fuzzy(double v) noexcept { t_fuzzy = v; }
void set_glue(int32_t v) noexcept { t_glue = v; }

void set_threads(int32_t n) {
    g_threads.store(n);
    if (n > 0) OSD_ThreadPool::DefaultPool()->SetNbDefaultThreadsToLaunch(n);
}

// The identities of the parts (faces, edges, vertices) of the shape: two shapes that have one in common share data.
rust::Vec<uint64_t> shared_keys(const Shape& sh) {
    return guarded_free("keys", [&] {
        rust::Vec<uint64_t> out;
        for (TopAbs_ShapeEnum t : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
            TopTools_IndexedMapOfShape m;
            TopExp::MapShapes(sh.s, t, m);
            for (int i = 1; i <= m.Extent(); ++i) {
                const TopoDS_Shape& p = m.FindKey(i);
                out.push_back((uint64_t)(uintptr_t)p.TShape().get());
                // the geometry too: shapes that have the same surface or curve are not meshed at the same moment either
                TopLoc_Location loc;
                if (t == TopAbs_FACE) {
                    Handle(Geom_Surface) g = BRep_Tool::Surface(TopoDS::Face(p), loc);
                    if (!g.IsNull()) out.push_back((uint64_t)(uintptr_t)g.get());
                } else if (t == TopAbs_EDGE) {
                    double a, b;
                    Handle(Geom_Curve) g = BRep_Tool::Curve(TopoDS::Edge(p), loc, a, b);
                    if (!g.IsNull()) out.push_back((uint64_t)(uintptr_t)g.get());
                }
            }
        }
        return out;
    });
}

}  // namespace rol

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Faces of one body that nearly coincide (R3-2): faces of the same kind (plane, cylinder, cone, sphere) whose surfaces are less than a tolerance apart
// over the whole face (a wall made of pieces of two cylinders whose axes are 0.01 mm apart, left by earlier operations). Every face of such a group is put
// on one surface, that of the faces with the largest area; the parameters of a face stay, so its curves on the surface stay as well: the curves of its edges
// and its corners are moved with it, the curves of those edges on the faces that do not move are projected anew, and the tolerances follow.
#include <BRepTools_Modification.hxx>
#include <BRepTools_Modifier.hxx>
#include <TopoDS_Iterator.hxx>
#include <BRepLib.hxx>
#include <GeomProjLib.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <ElSLib.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Cone.hxx>
#include <gp_Sphere.hxx>
#include <gp_Pln.hxx>

namespace rol {
namespace {

struct NearSurf {
    int kind = -1;  // 0 plane, 1 cylinder, 2 cone, 3 sphere
    gp_Ax3 pos;
    double r = 0.0;
    double ang = 0.0;
};

bool near_surf_of(const TopoDS_Face& f, NearSurf& out) {
    Handle(Geom_Surface) s = BRep_Tool::Surface(f);
    if (s.IsNull()) return false;
    while (true) {
        Handle(Geom_RectangularTrimmedSurface) t = Handle(Geom_RectangularTrimmedSurface)::DownCast(s);
        if (t.IsNull()) break;
        s = t->BasisSurface();
    }
    if (Handle(Geom_Plane) p = Handle(Geom_Plane)::DownCast(s); !p.IsNull()) {
        out.kind = 0;
        out.pos = p->Position();
    } else if (Handle(Geom_CylindricalSurface) c = Handle(Geom_CylindricalSurface)::DownCast(s); !c.IsNull()) {
        out.kind = 1;
        out.pos = c->Position();
        out.r = c->Radius();
    } else if (Handle(Geom_ConicalSurface) c = Handle(Geom_ConicalSurface)::DownCast(s); !c.IsNull()) {
        out.kind = 2;
        out.pos = c->Position();
        out.r = c->RefRadius();
        out.ang = c->SemiAngle();
    } else if (Handle(Geom_SphericalSurface) c = Handle(Geom_SphericalSurface)::DownCast(s); !c.IsNull()) {
        out.kind = 3;
        out.pos = c->Position();
        out.r = c->Radius();
    } else {
        return false;
    }
    return true;
}

Handle(Geom_Surface) near_geom(const NearSurf& n) {
    switch (n.kind) {
        case 0: return new Geom_Plane(n.pos);
        case 1: return new Geom_CylindricalSurface(n.pos, n.r);
        case 2: return new Geom_ConicalSurface(n.pos, n.ang, n.r);
        default: return new Geom_SphericalSurface(n.pos, n.r);
    }
}

// (u, v) of a point on an analytic surface and the point at (u, v)
void near_uv(const NearSurf& n, const gp_Pnt& p, double& u, double& v) {
    switch (n.kind) {
        case 0: ElSLib::Parameters(gp_Pln(n.pos), p, u, v); break;
        case 1: ElSLib::Parameters(gp_Cylinder(n.pos, n.r), p, u, v); break;
        case 2: ElSLib::Parameters(gp_Cone(n.pos, n.ang, n.r), p, u, v); break;
        default: ElSLib::Parameters(gp_Sphere(n.pos, n.r), p, u, v); break;
    }
}
gp_Pnt near_value(const NearSurf& n, double u, double v) {
    switch (n.kind) {
        case 0: return ElSLib::Value(u, v, gp_Pln(n.pos));
        case 1: return ElSLib::Value(u, v, gp_Cylinder(n.pos, n.r));
        case 2: return ElSLib::Value(u, v, gp_Cone(n.pos, n.ang, n.r));
        default: return ElSLib::Value(u, v, gp_Sphere(n.pos, n.r));
    }
}

// the distance of a point from an analytic surface
double near_dist(const NearSurf& n, const gp_Pnt& p) {
    double u, v;
    near_uv(n, p, u, v);
    return p.Distance(near_value(n, u, v));
}

// the surface `own` moved onto `to` (same kind, nearly the same): its frame and the sense of its normal stay, so a point at (u, v) moves by the
// small difference of the two surfaces and the curves of the face on its surface stay valid
NearSurf near_moved(const NearSurf& own, const NearSurf& to) {
    NearSurf out = own;
    const gp_Dir d0 = own.pos.Direction(), dt = to.pos.Direction();
    const double s = d0.Dot(dt) < 0 ? -1.0 : 1.0;
    gp_Dir dir = s > 0 ? dt : dt.Reversed();
    gp_Pnt loc = own.pos.Location();
    if (own.kind == 0) {
        // onto the plane `to`
        gp_Vec off(to.pos.Location(), loc);
        loc = loc.Translated(gp_Vec(dt) * -off.Dot(gp_Vec(dt)));
    } else if (own.kind == 1 || own.kind == 2) {
        // onto the axis of `to`
        gp_Vec off(to.pos.Location(), loc);
        loc = to.pos.Location().Translated(gp_Vec(dt) * off.Dot(gp_Vec(dt)));
    } else {
        loc = to.pos.Location();
    }
    gp_Vec x(own.pos.XDirection());
    x -= gp_Vec(dir) * x.Dot(gp_Vec(dir));
    if (x.Magnitude() < 1e-9) x = gp_Vec(to.pos.XDirection());
    gp_Ax3 ax(loc, dir, gp_Dir(x));
    if (!own.pos.Direct()) ax.YReverse();
    out.pos = ax;
    if (own.kind == 1 || own.kind == 3) out.r = to.r;
    if (own.kind == 2) {
        out.ang = s * to.ang;
        out.r = to.r + std::tan(to.ang) * gp_Vec(to.pos.Location(), loc).Dot(gp_Vec(dt));
    }
    return out;
}

// points of a face to compare its surface with another: the corners and points along every edge
std::vector<gp_Pnt> near_samples(const TopoDS_Face& f) {
    std::vector<gp_Pnt> pts;
    for (TopExp_Explorer ex(f, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& e = TopoDS::Edge(ex.Current());
        if (BRep_Tool::Degenerated(e)) continue;
        BRepAdaptor_Curve c(e);
        const double a = c.FirstParameter(), b = c.LastParameter();
        for (int k = 0; k <= 8; ++k) pts.push_back(c.Value(a + (b - a) * k / 8.0));
    }
    // and the middle of the face
    BRepAdaptor_Surface s(f);
    pts.push_back(s.Value((s.FirstUParameter() + s.LastUParameter()) / 2, (s.FirstVParameter() + s.LastVParameter()) / 2));
    return pts;
}

struct NearFaceGroups {
    // per face (index from 0): the surface it is moved onto (kind -1: stays) and the largest distance any of its points moves
    std::vector<NearSurf> target;
    std::vector<double> moved;
    std::vector<int> group;
};

NearFaceGroups near_face_groups(const Shape& sh, double tol) {
    const int n = sh.faces.Extent();
    NearFaceGroups out;
    out.target.assign(n, NearSurf());
    out.moved.assign(n, 0.0);
    out.group.assign(n, -1);
    std::vector<NearSurf> surf(n);
    std::vector<double> area(n, 0.0);
    std::vector<std::vector<gp_Pnt>> pts(n);
    for (int i = 0; i < n; ++i) {
        const TopoDS_Face& f = TopoDS::Face(sh.faces.FindKey(i + 1));
        if (!near_surf_of(f, surf[i])) continue;
        GProp_GProps g;
        BRepGProp::SurfaceProperties(f, g);
        area[i] = g.Mass();
        // the points on the surface itself (an edge may lie off it by its tolerance)
        pts[i] = near_samples(f);
        for (gp_Pnt& p : pts[i]) {
            double u, v;
            near_uv(surf[i], p, u, v);
            p = near_value(surf[i], u, v);
        }
    }
    // the largest distance of the points of face j from the surface of face i
    auto off = [&](int i, int j) {
        double m = 0.0;
        for (const gp_Pnt& p : pts[j]) {
            m = std::max(m, near_dist(surf[i], p));
            if (m > tol) break;
        }
        return m;
    };
    auto same_params = [&](const NearSurf& a, const NearSurf& b) {
        const double par = gp_Vec(a.pos.Direction()).Crossed(gp_Vec(b.pos.Direction())).Magnitude();
        if (a.kind == 0) return par < 1e-3;
        if (a.kind == 1) return par < 1e-3 && std::fabs(a.r - b.r) <= tol;
        if (a.kind == 2) {
            const double sa = a.pos.Direction().Dot(b.pos.Direction()) < 0 ? -1.0 : 1.0;
            return par < 1e-3 && std::fabs(a.ang - sa * b.ang) < 1e-3;
        }
        return std::fabs(a.r - b.r) <= tol && a.pos.Location().Distance(b.pos.Location()) <= tol;
    };
    // faces whose surfaces are within the tolerance of each other (both ways), grouped; a surface equal to within 1e-7 is the same surface
    std::vector<int> parent(n);
    for (int i = 0; i < n; ++i) parent[i] = i;
    std::function<int(int)> root = [&](int i) { return parent[i] == i ? i : parent[i] = root(parent[i]); };
    std::vector<int> same(n);
    for (int i = 0; i < n; ++i) same[i] = i;
    for (int i = 0; i < n; ++i) {
        if (surf[i].kind < 0) continue;
        check_cancelled();
        for (int j = i + 1; j < n; ++j) {
            if (surf[j].kind != surf[i].kind || !same_params(surf[i], surf[j])) continue;
            const double a = off(i, j);
            if (a > tol) continue;
            const double b = off(j, i);
            if (b > tol) continue;
            parent[root(j)] = root(i);
            if (std::max(a, b) <= 1e-7) {
                int si = same[i], sj = same[j];
                while (same[si] != si) si = same[si];
                while (same[sj] != sj) sj = same[sj];
                same[sj] = si;
            }
        }
    }
    auto top = [&](int i) {
        while (same[i] != i) i = same[i];
        return i;
    };
    // in every group one surface stays: the one whose axis (a cylinder, a cone) or centre (a sphere) the most faces of the body share, by their area (a
    // wall whose pieces lie on two axes goes onto the axis of the bore and of the other round faces), else the one of the largest area
    auto axis_of = [&](const NearSurf& a, const NearSurf& b) {
        if (a.kind == 0 || b.kind == 0) return false;
        if (a.kind == 3 || b.kind == 3) return a.kind == 3 && b.kind == 3 && a.pos.Location().Distance(b.pos.Location()) <= 1e-7;
        const gp_Vec da(a.pos.Direction()), db(b.pos.Direction());
        if (da.Crossed(db).Magnitude() > 1e-9) return false;
        const gp_Vec off(a.pos.Location(), b.pos.Location());
        return (off - da * off.Dot(da)).Magnitude() <= 1e-7;
    };
    std::map<int, std::map<int, double>> groups;
    for (int i = 0; i < n; ++i) {
        if (surf[i].kind < 0) continue;
        double& w = groups[root(i)][top(i)];
        w += area[i];
    }
    for (auto& [g, subs] : groups) {
        if (subs.size() < 2) continue;
        for (auto& [sub, w] : subs) {
            for (int j = 0; j < n; ++j)
                if (surf[j].kind >= 0 && root(j) != g && axis_of(surf[sub], surf[j])) w += area[j];
        }
    }
    int gid = 0;
    for (auto& [g, subs] : groups) {
        if (subs.size() < 2) continue;
        int best = -1;
        double ba = -1.0;
        for (auto& [s, a] : subs)
            if (a > ba) ba = a, best = s;
        for (int i = 0; i < n; ++i) {
            if (surf[i].kind < 0 || root(i) != g) continue;
            out.group[i] = gid;
            if (top(i) == best) continue;
            out.target[i] = near_moved(surf[i], surf[best]);
            double m = 0.0;
            for (const gp_Pnt& p : pts[i]) {
                double u, v;
                near_uv(surf[i], p, u, v);
                m = std::max(m, near_value(surf[i], u, v).Distance(near_value(out.target[i], u, v)));
            }
            out.moved[i] = m;
        }
        ++gid;
    }
    return out;
}

class NearFacesModification : public BRepTools_Modification {
public:
    NearFacesModification(const Shape& sh, const NearFaceGroups& g) : sh_(sh), g_(g) {
        TopExp::MapShapesAndAncestors(sh.s, TopAbs_EDGE, TopAbs_FACE, edge_faces_);
        TopExp::MapShapesAndAncestors(sh.s, TopAbs_VERTEX, TopAbs_FACE, vertex_faces_);
    }

    bool NewSurface(const TopoDS_Face& F, Handle(Geom_Surface)& S, TopLoc_Location& L, double& Tol, bool& RevWires, bool& RevFace) override {
        const int i = moved_index(F);
        if (i < 0) return false;
        S = near_geom(g_.target[i]);
        L = TopLoc_Location();
        Tol = BRep_Tool::Tolerance(F);
        RevWires = false;
        RevFace = false;
        return true;
    }

    bool NewCurve(const TopoDS_Edge& E, Handle(Geom_Curve)& C, TopLoc_Location& L, double& Tol) override {
        Handle(Geom_Curve) c = new_curve(E);
        if (c.IsNull()) return false;
        C = c;
        L = TopLoc_Location();
        Tol = BRep_Tool::Tolerance(E);
        return true;
    }

    bool NewPoint(const TopoDS_Vertex& V, gp_Pnt& P, double& Tol) override {
        std::vector<int> m = moved_faces(vertex_faces_, V);
        if (m.empty() || anchored(vertex_faces_, V)) return false;
        P = map_point(m, BRep_Tool::Pnt(V));
        Tol = BRep_Tool::Tolerance(V);
        return true;
    }

    bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&, Handle(Geom2d_Curve)& C, double& Tol) override {
        double a, b;
        Handle(Geom2d_Curve) old = BRep_Tool::CurveOnSurface(E, F, a, b);
        const bool kept = anchored(edge_faces_, E);
        if (moved_index(F) >= 0 && !kept) {
            // the parameters of a moved face stay: its curve on the new surface is the old one (given anew, because the new surface is another object)
            if (old.IsNull()) return false;
            C = Handle(Geom2d_Curve)::DownCast(old->Copy());
            Tol = BRep_Tool::Tolerance(E);
            return true;
        }
        // an edge that stays (it lies on a face of the group that is not moved) keeps its curves on the faces that are not moved, and gets its curve on a
        // moved face anew, by projection
        if (kept && moved_index(F) < 0) return false;
        Handle(Geom_Curve) c3 = kept ? BRep_Tool::Curve(E, a, b) : new_curve(E);
        if (c3.IsNull()) return false;
        TopLoc_Location fl;
        Handle(Geom_Surface) s = moved_index(F) >= 0 ? near_geom(g_.target[moved_index(F)]) : BRep_Tool::Surface(F, fl);
        NearSurf kind;
        if (!kept && !old.IsNull() && !(near_surf_of(F, kind) && kind.kind == 0)) {
            // on a face that is not flat the old curve stays (the edge moved less than the tolerance; its tolerance grows to cover it)
            C = Handle(Geom2d_Curve)::DownCast(old->Copy());
            Tol = BRep_Tool::Tolerance(E);
            return true;
        }
        Handle(Geom_Curve) local = Handle(Geom_Curve)::DownCast(c3->Transformed(fl.Transformation().Inverted()));
        double t = std::max(BRep_Tool::Tolerance(E), 1e-7);
        Handle(Geom2d_Curve) p = GeomProjLib::Curve2d(local, a, b, s, t);
        if (p.IsNull()) return false;
        // a periodic surface: the new curve in the same period as the old one
        if (!old.IsNull()) {
            const double mid = (a + b) / 2;
            gp_Pnt2d po = old->Value(mid), pn = p->Value(mid);
            gp_Vec2d shift(0, 0);
            if (s->IsUPeriodic()) shift.SetX(std::round((po.X() - pn.X()) / s->UPeriod()) * s->UPeriod());
            if (s->IsVPeriodic()) shift.SetY(std::round((po.Y() - pn.Y()) / s->VPeriod()) * s->VPeriod());
            if (shift.Magnitude() > 0) p->Translate(shift);
        }
        C = p;
        Tol = std::max(t, BRep_Tool::Tolerance(E));
        return true;
    }

    bool NewParameter(const TopoDS_Vertex& V, const TopoDS_Edge& E, double& P, double& Tol) override {
        const bool stays = anchored(vertex_faces_, V);
        Handle(Geom_Curve) moved = new_curve(E);
        // the curve moved with its corners: the parameters stay; neither moved: nothing to do
        if (!moved.IsNull() && !stays) return false;
        if (moved.IsNull() && stays) return false;
        std::vector<int> m = moved_faces(vertex_faces_, V);
        if (m.empty() && moved.IsNull()) return false;
        // a corner that moved is found on the curve that stayed, a corner that stayed on the curve that moved
        double a, b;
        Handle(Geom_Curve) c;
        if (moved.IsNull()) {
            c = BRep_Tool::Curve(E, a, b);
        } else {
            c = moved;
            BRep_Tool::Range(E, a, b);
        }
        if (c.IsNull()) return false;
        const gp_Pnt np = stays ? BRep_Tool::Pnt(V) : map_point(m, BRep_Tool::Pnt(V));
        GeomAPI_ProjectPointOnCurve pr(np, c);
        if (pr.NbPoints() == 0) return false;
        P = pr.LowerDistanceParameter();
        // on a closed curve the parameter in the same period as before (a corner at the start of a circle stays at its start)
        if (c->IsPeriodic()) {
            const double old = BRep_Tool::Parameter(V, E), per = c->Period();
            P += std::round((old - P) / per) * per;
        }
        Tol = std::max(BRep_Tool::Tolerance(V), pr.LowerDistance());
        return true;
    }

    GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&, const TopoDS_Face&, const TopoDS_Face&) override {
        return BRep_Tool::Continuity(E, F1, F2);
    }

private:
    // an edge or a corner that lies on a face of a group that is not moved (the surface the others are moved onto): it is on that surface already and stays
    // where it is (moved with the faces it would leave the face that stays by the whole move: the repair of R3-2 left the edges of the moved pieces of a wall
    // with a tolerance of the size of the move, R3-5)
    bool anchored(const TopTools_IndexedDataMapOfShapeListOfShape& m, const TopoDS_Shape& s) {
        auto it = anchored_.find(s.TShape().get());
        if (it != anchored_.end()) return it->second;
        bool out = false;
        const int k = m.FindIndex(s);
        if (k != 0) {
            std::vector<int> groups_moved, groups_stay;
            for (const TopoDS_Shape& f : m.FindFromIndex(k)) {
                const int i = sh_.faces.FindIndex(f) - 1;
                if (i < 0 || g_.group[i] < 0) continue;
                (g_.target[i].kind < 0 ? groups_stay : groups_moved).push_back(g_.group[i]);
            }
            for (int g : groups_moved)
                if (std::find(groups_stay.begin(), groups_stay.end(), g) != groups_stay.end()) out = true;
        }
        anchored_[s.TShape().get()] = out;
        return out;
    }
    int moved_index(const TopoDS_Shape& f) const {
        const int i = sh_.faces.FindIndex(f) - 1;
        if (i < 0 || g_.target[i].kind < 0) return -1;
        return i;
    }
    std::vector<int> moved_faces(const TopTools_IndexedDataMapOfShapeListOfShape& m, const TopoDS_Shape& s) const {
        std::vector<int> out;
        const int k = m.FindIndex(s);
        if (k == 0) return out;
        for (const TopoDS_Shape& f : m.FindFromIndex(k)) {
            const int i = moved_index(f);
            if (i >= 0 && std::find(out.begin(), out.end(), i) == out.end()) out.push_back(i);
        }
        return out;
    }
    // a point of the faces `m` moved with each of them in turn (the point keeps its parameters on each)
    gp_Pnt map_point(const std::vector<int>& m, gp_Pnt p) const {
        for (int i : m) {
            NearSurf own;
            near_surf_of(TopoDS::Face(sh_.faces.FindKey(i + 1)), own);
            double u, v;
            near_uv(own, p, u, v);
            const gp_Pnt on = near_value(own, u, v);
            // what the point is off its own surface (its tolerance) it keeps
            p = near_value(g_.target[i], u, v).Translated(gp_Vec(on, p));
        }
        return p;
    }
    Handle(Geom_Curve) new_curve(const TopoDS_Edge& E) {
        auto it = curves_.find(E.TShape().get());
        if (it != curves_.end()) return it->second;
        Handle(Geom_Curve) out;
        std::vector<int> m = anchored(edge_faces_, E) ? std::vector<int>() : moved_faces(edge_faces_, E);
        double a, b;
        Handle(Geom_Curve) c = m.empty() || BRep_Tool::Degenerated(E) ? Handle(Geom_Curve)() : BRep_Tool::Curve(E, a, b);
        if (!c.IsNull()) {
            // moved as a whole when the move is the same everywhere along it (a cylinder moved across its axis, a plane along its normal): the kind of the curve stays
            const gp_Pnt p0 = c->Value(a), p1 = c->Value((a + b) / 2), p2 = c->Value(b);
            const gp_Vec t0(p0, map_point(m, p0)), t1(p1, map_point(m, p1)), t2(p2, map_point(m, p2));
            if ((t1 - t0).Magnitude() < 1e-9 && (t2 - t0).Magnitude() < 1e-9) {
                out = Handle(Geom_Curve)::DownCast(c->Translated(t0));
            } else {
                // else through moved points at the same parameters
                const int k = 64;
                TColgp_Array1OfPnt ps(1, k + 1);
                TColStd_Array1OfReal us(1, k + 1);
                for (int j = 0; j <= k; ++j) {
                    const double u = a + (b - a) * j / k;
                    ps.SetValue(j + 1, map_point(m, c->Value(u)));
                    us.SetValue(j + 1, u);
                }
                GeomAPI_PointsToBSpline fit(ps, us, 3, 8, GeomAbs_C2, 1e-7);
                if (fit.IsDone()) out = fit.Curve();
            }
        }
        curves_[E.TShape().get()] = out;
        return out;
    }

    const Shape& sh_;
    const NearFaceGroups& g_;
    TopTools_IndexedDataMapOfShapeListOfShape edge_faces_, vertex_faces_;
    std::map<const void*, Handle(Geom_Curve)> curves_;
    std::map<const void*, bool> anchored_;
};

}  // namespace

rust::Vec<double> near_faces(const Shape& sh, double tol) {
    return guarded("near_faces", [&] {
        NearFaceGroups g = near_face_groups(sh, tol);
        rust::Vec<double> out;
        for (size_t i = 0; i < g.target.size(); ++i) {
            if (g.group[i] < 0) continue;
            out.push_back((double)i);
            out.push_back((double)g.group[i]);
            out.push_back(g.target[i].kind < 0 ? 0.0 : g.moved[i]);
        }
        return out;
    });
}

namespace {

// the outward normal of a face on an analytic surface at a point of the surface (zero where the surface has none, at the apex of a cone or a pole)
gp_Vec near_normal(const NearSurf& n, const TopoDS_Face& f, const gp_Pnt& p) {
    double u, v;
    near_uv(n, p, u, v);
    gp_Pnt q;
    gp_Vec du, dv;
    switch (n.kind) {
        case 0: ElSLib::D1(u, v, gp_Pln(n.pos), q, du, dv); break;
        case 1: ElSLib::D1(u, v, gp_Cylinder(n.pos, n.r), q, du, dv); break;
        case 2: ElSLib::D1(u, v, gp_Cone(n.pos, n.ang, n.r), q, du, dv); break;
        default: ElSLib::D1(u, v, gp_Sphere(n.pos, n.r), q, du, dv); break;
    }
    gp_Vec nv = du.Crossed(dv);
    if (nv.Magnitude() < 1e-12) return gp_Vec(0, 0, 0);
    nv.Normalize();
    if (f.Orientation() == TopAbs_REVERSED) nv.Reverse();
    return nv;
}

// Whether points of face `fj` lie over face `fi` with the material between them: a point of `fj` that falls inside `fi` (not only on its edge) lies on the
// side of `fi` the material is on, and `fj` faces away from `fi`. Most such points must say so.
bool thin_over(const TopoDS_Face& fi, const NearSurf& si, const TopoDS_Face& fj, const NearSurf& sj, const std::vector<gp_Pnt>& pj, double tol) {
    int yes = 0, no = 0;
    for (const gp_Pnt& p : pj) {
        BRepClass_FaceClassifier cls;
        cls.Perform(fi, p, tol);
        if (cls.State() != TopAbs_IN) continue;
        double u, v;
        near_uv(si, p, u, v);
        const gp_Pnt q = near_value(si, u, v);
        const gp_Vec d(q, p);
        if (d.Magnitude() <= 1e-7) continue;
        const gp_Vec ni = near_normal(si, fi, q), nj = near_normal(sj, fj, p);
        if (ni.Magnitude() < 0.5 || nj.Magnitude() < 0.5) continue;
        if (d.Dot(ni) < 0.0 && nj.Dot(ni) < 0.0) ++yes; else ++no;
    }
    return yes > 0 && yes >= no;
}

}  // namespace

// R3-3: thin parts along faces that nearly coincide (the sliver a cut leaves between its wall and a wall of the body a hundredth of a millimetre off): pairs of
// faces of the same kind (plane, cylinder, cone, sphere) whose surfaces are more than 1e-7 and at most `tol` apart over both faces, that lie over each other
// and bound the material from both sides. Triples (face, face, the largest distance of the two surfaces over them). Faces on two sides of a narrow gap and
// pieces of one wall (the material on the same side) are not thin parts.
rust::Vec<double> thin_parts(const Shape& sh, double tol) {
    return guarded("thin_parts", [&] {
        const int n = sh.faces.Extent();
        std::vector<NearSurf> surf(n);
        std::vector<std::vector<gp_Pnt>> pts(n);
        for (int i = 0; i < n; ++i) {
            const TopoDS_Face& f = TopoDS::Face(sh.faces.FindKey(i + 1));
            if (!near_surf_of(f, surf[i])) continue;
            pts[i] = near_samples(f);
        }
        auto off = [&](int i, int j) {
            double m = 0.0;
            for (const gp_Pnt& p : pts[j]) {
                m = std::max(m, near_dist(surf[i], p));
                if (m > tol) break;
            }
            return m;
        };
        auto same_params = [&](const NearSurf& a, const NearSurf& b) {
            const double par = gp_Vec(a.pos.Direction()).Crossed(gp_Vec(b.pos.Direction())).Magnitude();
            if (a.kind == 0) return par < 1e-3;
            if (a.kind == 1) return par < 1e-3 && std::fabs(a.r - b.r) <= tol;
            if (a.kind == 2) {
                const double sa = a.pos.Direction().Dot(b.pos.Direction()) < 0 ? -1.0 : 1.0;
                return par < 1e-3 && std::fabs(a.ang - sa * b.ang) < 1e-3;
            }
            return std::fabs(a.r - b.r) <= tol && a.pos.Location().Distance(b.pos.Location()) <= tol;
        };
        rust::Vec<double> out;
        for (int i = 0; i < n; ++i) {
            if (surf[i].kind < 0) continue;
            check_cancelled();
            for (int j = i + 1; j < n; ++j) {
                if (surf[j].kind != surf[i].kind || !same_params(surf[i], surf[j])) continue;
                const double a = off(i, j);
                if (a > tol) continue;
                const double b = off(j, i);
                if (b > tol || std::max(a, b) <= 1e-7) continue;
                const TopoDS_Face& fi = TopoDS::Face(sh.faces.FindKey(i + 1));
                const TopoDS_Face& fj = TopoDS::Face(sh.faces.FindKey(j + 1));
                // pieces of one wall have the material on the same side: their normals at the middle of one agree (no classification needed)
                const gp_Pnt mj = pts[j].back();
                if (near_normal(surf[i], fi, mj).Dot(near_normal(surf[j], fj, mj)) > 0.5) continue;
                if (!thin_over(fi, surf[i], fj, surf[j], pts[j], tol) && !thin_over(fj, surf[j], fi, surf[i], pts[i], tol)) continue;
                out.push_back((double)i);
                out.push_back((double)j);
                out.push_back(std::max(a, b));
            }
        }
        return out;
    });
}

OpResult unify_near_faces(const Shape& sh, double tol) {
    return guarded("unify_near_faces", [&] {
        // on a copy: the modifier shares what it does not change with its input, and the tolerances set below must not reach the body of the document
        BRepBuilderAPI_Copy cp(sh.s, true, false);
        Shape src(cp.Shape());
        NearFaceGroups g = near_face_groups(src, tol);
        Handle(NearFacesModification) mod = new NearFacesModification(src, g);
        BRepTools_Modifier mk(src.s);
        mk.Perform(mod);
        if (!mk.IsDone()) fail("the faces could not be put on one surface");
        check_cancelled();
        TopoDS_Shape res = mk.ModifiedShape(src.s);
        // only the edges and corners that changed get the parameters and the tolerances their new curves need: a pass over the whole shape lost a face of a
        // thread; an edge where that fails keeps what the modifier gave it, and the check of the result (finish) judges the body
        BRep_Builder bb;
        TopoDS_Compound changed;
        bb.MakeCompound(changed);
        for (int i = 1; i <= src.edges.Extent(); ++i) {
            const TopoDS_Shape& e = src.edges.FindKey(i);
            const TopoDS_Shape& ne = mk.ModifiedShape(e);
            if (ne.IsSame(e)) continue;
            bb.Add(changed, ne);
            try {
                BRepLib::SameParameter(ne, 1e-7, true);
            } catch (Standard_Failure&) {
            }
        }
        BRepLib::UpdateTolerances(changed, false);
        OpResult r;
        r.shape = wrap(first_solid(res));
        for (int i = 1; i <= src.faces.Extent(); ++i) {
            int idx = r.shape->faces.FindIndex(mk.ModifiedShape(src.faces.FindKey(i)));
            if (idx > 0) {
                r.history.push_back(0);
                r.history.push_back((uint32_t)(i - 1));
                r.history.push_back((uint32_t)(idx - 1));
            }
        }
        return r;
    });
}

}  // namespace rol

// ---- the exact thread (R4-2, variant b) of docs/design/thread-cuts.md): a preparation of 0.5.1, only tests call it ------------------------------------------------------------------------

#include <Geom_BSplineSurface.hxx>
#include <Geom_Line.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <TColStd_Array1OfInteger.hxx>
#include <TColStd_Array1OfReal.hxx>

namespace rol {

// The poles of the Bezier curve that has the values and the first six derivatives of (cos, sin) at both ends of the angles from `a` to `a + w`. Over half a turn it is 6e-9 of the radius off
// the circle. Its parameter runs evenly with the angle, so a helix has the same poles with an even z, and every helix of a chunk of a thread has the same parameter.
static void round_poles(double a, double w, double (&x)[14], double (&y)[14]) {
    const int n = 13;
    for (int end = 0; end < 2; ++end) {
        const double at = end ? a + w : a, sign = end ? -1.0 : 1.0;
        double dx[7], dy[7];
        for (int j = 0; j < 7; ++j) {
            double fall = std::pow(sign * w, j);  // over n (n - 1) ... (n - j + 1)
            for (int q = 0; q < j; ++q) fall /= n - q;
            dx[j] = std::cos(at + j * M_PI / 2) * fall;
            dy[j] = std::sin(at + j * M_PI / 2) * fall;
        }
        for (int k = 0; k < 7; ++k) {
            double c = 1.0, sx = 0.0, sy = 0.0;
            for (int j = 0; j <= k; ++j) {
                sx += c * dx[j];
                sy += c * dy[j];
                c = c * (k - j) / (j + 1);
            }
            x[end ? n - k : k] = sx;
            y[end ? n - k : k] = sy;
        }
    }
}

// `d`: origin, axis, x direction (3 each), pitch, turns, hand (1 right, -1 left), start angle, half angle of the cone (positive opens along the axis). `profile`: (radius, height) of the corners of a closed polygon in a plane through the axis.
// A side of the polygon that is parallel to the axis (on a cone: to its generatrix) becomes pieces of the real cylinder (cone) bounded by exact lines on it, any other side ruled pieces between
// the helices of its two corners.
std::shared_ptr<Shape> exact_thread(rust::Slice<const double> d, rust::Slice<const double> profile) {
    return guarded("exact_thread", [&] {
        const gp_Pnt o(d[0], d[1], d[2]);
        const gp_Dir z(d[3], d[4], d[5]), xd(d[6], d[7], d[8]);
        const gp_Ax3 ax(o, z, z.Crossed(xd.Crossed(z)));
        const double pitch = d[9], turns = d[10], hand = d[11], start = d[12], taper = std::tan(d[13]), slant = 1.0 / std::cos(d[13]);
        const int n = (int)profile.size() / 2, chunks = std::max(1, (int)std::ceil(turns * 2.0 - 1e-9));
        if (n < 3 || pitch <= 1e-9 || turns <= 1e-9) fail("the thread needs a profile, a pitch and a length");
        const double w = turns * 2.0 * M_PI / chunks, rise = turns * pitch / chunks, len = std::hypot(w, rise * slant), grow = rise * taper;
        auto R = [&](int i) { return profile[2 * (i % n)]; };
        auto H = [&](int i) { return profile[2 * (i % n) + 1]; };
        double area = 0.0;
        for (int i = 0; i < n; ++i) {
            if (std::min(R(i), R(i) + grow * chunks) <= 1e-6) fail("the profile reaches the axis");
            area += R(i) * H(i + 1) - R(i + 1) * H(i);
        }
        const gp_Vec X(ax.XDirection()), Y(ax.YDirection()), Z(ax.Direction());
        auto place = [&](double x, double y, double h) { return o.Translated(X * x + Y * y + Z * h); };
        const double tol = 1e-7;
        BRep_Builder b;
        std::vector<char> round(n, 0);
        std::vector<double> side(n);
        for (int i = 0; i < n; ++i) {
            side[i] = std::hypot(R(i + 1) - R(i), H(i + 1) - H(i));
            if (side[i] < 1e-6) fail("two corners of the profile are one");
            round[i] = std::abs(R(i + 1) - R(i) - taper * (H(i + 1) - H(i))) < 1e-9;
        }
        auto angle = [&](int k) { return start + hand * w * k; };
        std::vector<std::vector<TopoDS_Vertex>> V(chunks + 1, std::vector<TopoDS_Vertex>(n));
        std::vector<std::vector<TopoDS_Edge>> across(chunks + 1, std::vector<TopoDS_Edge>(n)), along(chunks, std::vector<TopoDS_Edge>(n));
        for (int k = 0; k <= chunks; ++k) {
            const double c = std::cos(angle(k)), s = std::sin(angle(k));
            for (int i = 0; i < n; ++i) b.MakeVertex(V[k][i], place((R(i) + grow * k) * c, (R(i) + grow * k) * s, H(i) + rise * k), tol);
            for (int i = 0; i < n; ++i) {
                const gp_Pnt p = BRep_Tool::Pnt(V[k][i]), q = BRep_Tool::Pnt(V[k][(i + 1) % n]);
                b.MakeEdge(across[k][i], new Geom_Line(p, gp_Dir(gp_Vec(p, q))), tol);
                b.Add(across[k][i], V[k][i].Oriented(TopAbs_FORWARD));
                b.Add(across[k][i], V[k][(i + 1) % n].Oriented(TopAbs_REVERSED));
                b.Range(across[k][i], 0.0, side[i]);
            }
        }
        TColStd_Array1OfReal ku(1, 2), kv(1, 2);
        TColStd_Array1OfInteger mu(1, 2), mv(1, 2);
        ku(1) = 0.0; ku(2) = len; kv(1) = 0.0;
        mu(1) = mu(2) = 15; mv(1) = mv(2) = 2;
        TopoDS_Shell shell;
        b.MakeShell(shell);
        TopLoc_Location here;
        for (int k = 0; k < chunks; ++k) {
            double cx[14], cy[14];
            round_poles(angle(k), hand * w, cx, cy);
            // the circle times the radius, which grows evenly: the product of the two polynomials, one degree higher
            auto pole = [&](int i, int j) {
                const double b1 = j / 14.0, b0 = 1.0 - b1, r0 = R(i) + grow * k, r1 = r0 + grow;
                const double x = (j < 14 ? b0 * r0 * cx[j] : 0.0) + (j > 0 ? b1 * r1 * cx[j - 1] : 0.0), y = (j < 14 ? b0 * r0 * cy[j] : 0.0) + (j > 0 ? b1 * r1 * cy[j - 1] : 0.0);
                return place(x, y, H(i) + rise * (k + b1));
            };
            for (int i = 0; i < n; ++i) {
                TColgp_Array1OfPnt p(1, 15);
                for (int j = 0; j < 15; ++j) p(j + 1) = pole(i, j);
                b.MakeEdge(along[k][i], new Geom_BSplineCurve(p, ku, mu, 14), tol);
                b.Add(along[k][i], V[k][i].Oriented(TopAbs_FORWARD));
                b.Add(along[k][i], V[k + 1][i].Oriented(TopAbs_REVERSED));
                b.Range(along[k][i], 0.0, len);
            }
            for (int i = 0; i < n; ++i) {
                const int i2 = (i + 1) % n;
                TopoDS_Edge low = along[k][i], high = along[k][i2], first = across[k][i], last = across[k + 1][i];
                Handle(Geom_Surface) surf;
                Handle(Geom2d_Curve) cl, ch, cf, ce;
                bool straight = true;  // the outline runs counter-clockwise in the parameters of the surface
                if (round[i]) {
                    // (a surface of its own for every piece: an edge keeps one line for a surface, and where a turn ends its two neighbours need it a whole turn apart)
                    const double foot = R(i) - taper * H(i);
                    if (foot <= 1e-6) fail("the cone of the thread has its tip below the thread");
                    if (std::abs(taper) < 1e-12) surf = new Geom_CylindricalSurface(ax, R(i));
                    else surf = new Geom_ConicalSurface(ax, d[13], foot);
                    // (every piece within one turn of the surface)
                    const double u0 = angle(k) - 2.0 * M_PI * std::floor((std::min(angle(k), angle(k + 1)) + 1e-9) / (2.0 * M_PI)), u1 = u0 + hand * w;
                    const double h0 = (H(i) + rise * k) * slant, up = (H(i2) - H(i)) * slant, on = rise * slant;
                    const gp_Dir2d way(hand * w, on), axial(0.0, up);
                    cl = new Geom2d_Line(gp_Pnt2d(u0, h0), way);
                    ch = new Geom2d_Line(gp_Pnt2d(u0, h0 + up), way);
                    cf = new Geom2d_Line(gp_Pnt2d(u0, h0), axial);
                    ce = new Geom2d_Line(gp_Pnt2d(u1, h0 + on), axial);
                    straight = hand * up > 0.0;
                } else {
                    TColgp_Array2OfPnt p(1, 15, 1, 2);
                    for (int j = 0; j < 15; ++j) {
                        p(j + 1, 1) = pole(i, j);
                        p(j + 1, 2) = pole(i2, j);
                    }
                    kv(2) = side[i];
                    surf = new Geom_BSplineSurface(p, ku, kv, mu, mv, 14, 1);
                    cl = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0));
                    ch = new Geom2d_Line(gp_Pnt2d(0.0, side[i]), gp_Dir2d(1.0, 0.0));
                    cf = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(0.0, 1.0));
                    ce = new Geom2d_Line(gp_Pnt2d(len, 0.0), gp_Dir2d(0.0, 1.0));
                }
                b.UpdateEdge(low, cl, surf, here, tol);
                b.UpdateEdge(high, ch, surf, here, tol);
                b.UpdateEdge(first, cf, surf, here, tol);
                b.UpdateEdge(last, ce, surf, here, tol);
                TopoDS_Wire wire;
                b.MakeWire(wire);
                b.Add(wire, low.Oriented(TopAbs_FORWARD));
                b.Add(wire, last.Oriented(TopAbs_FORWARD));
                b.Add(wire, high.Oriented(TopAbs_REVERSED));
                b.Add(wire, first.Oriented(TopAbs_REVERSED));
                wire.Closed(Standard_True);
                TopoDS_Face f;
                b.MakeFace(f, surf, tol);
                b.Add(f, straight ? wire : TopoDS::Wire(wire.Reversed()));
                b.Add(shell, straight ? f : TopoDS::Face(f.Reversed()));
            }
        }
        for (int end = 0; end < 2; ++end) {
            const int k = end ? chunks : 0;
            // (the profile runs from the axis outwards and along it: counter-clockwise about the direction radial x axis when its area is positive)
            const gp_Vec radial = X * std::cos(angle(k)) + Y * std::sin(angle(k));
            const gp_Dir normal(radial.Crossed(Z));
            TopoDS_Wire wire;
            b.MakeWire(wire);
            for (int i = 0; i < n; ++i) b.Add(wire, across[k][i].Oriented(TopAbs_FORWARD));
            wire.Closed(Standard_True);
            TopoDS_Face f;
            b.MakeFace(f, new Geom_Plane(o, normal), tol);
            const bool ccw = area > 0.0;
            b.Add(f, ccw ? wire : TopoDS::Wire(wire.Reversed()));
            // the way round the start cap is that of the profile, round the end cap the other one
            const bool forward = ccw == (end == 0);
            b.Add(shell, forward ? f : TopoDS::Face(f.Reversed()));
        }
        shell.Closed(Standard_True);
        TopoDS_Solid solid;
        b.MakeSolid(solid);
        b.Add(solid, shell);
        BRepLib::OrientClosedSolid(solid);
        return wrap(solid);
    });
}

}  // namespace rol
