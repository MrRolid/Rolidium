// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
// A C interface to the STL path of nglib (the library of the mesh generator Netgen, LGPL-2.1, linked statically; D121). One call meshes a closed triangle surface.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <iostream>
#include <mutex>
#include <vector>
namespace nglib {
#include "nglib.h"
}
using namespace nglib;

extern "C" {

struct RnMesh {
    int np;
    int ne;
    double* points; // 3 * np
    int* tets;      // 4 * ne, zero based
    char err[256];
};

// Netgen keeps global state and prints on std::cout: one mesh at a time, and what it prints is dropped (stdout is the channel of the MCP server)
static std::mutex g_lock;

// The steps of the library are named on stderr when the caller asks for it (the process that only meshes does: the one that waits for it reads the last name when the library ends the process)
static int g_report = 0;
void rn_report_stages(int on) { g_report = on; }
static void at_stage(const char** stage, const char* name) {
    *stage = name;
    if (g_report) {
        std::fprintf(stderr, "stage: %s\n", name);
        std::fflush(stderr);
    }
}

static void fail(RnMesh* out, const char* what, int code) {
    std::snprintf(out->err, sizeof out->err, "%s (code %d)", what, code);
}

// tris: 9 numbers per triangle (outward, counter-clockwise); local: 4 numbers per place (x, y, z, size); returns 0 when it worked
int rn_mesh(const double* tris, int ntri, double maxh, double grading, const double* local, int nlocal, int optsteps, RnMesh* out) {
    std::memset(out, 0, sizeof *out);
    // the lock too: an error of the lock (std::system_error) must not cross the boundary either (D178)
    std::unique_lock<std::mutex> guard(g_lock, std::defer_lock);
    try {
        guard.lock();
    } catch (...) {
        fail(out, "the mesher could not be locked", 1);
        return 1;
    }
    std::streambuf* old_out = std::cout.rdbuf(nullptr);
    std::streambuf* old_err = std::cerr.rdbuf(nullptr);
    int status = 1;
    Ng_Mesh* mesh = nullptr;
    // what the library was doing, for the message when it throws
    const char* stage = "starting";
    // An exception of the library must not leave this function: the caller is not C++, and an exception that crosses the boundary ends the whole program
    try {
    Ng_Init();
    Ng_STL_Geometry* geom = Ng_STL_NewGeometry();
    do {
        at_stage(&stage, "reading the surface");
        for (int i = 0; i < ntri; i++) {
            Ng_STL_AddTriangle(geom, const_cast<double*>(&tris[9 * i]), const_cast<double*>(&tris[9 * i + 3]), const_cast<double*>(&tris[9 * i + 6]), nullptr);
        }
        Ng_Result r = Ng_STL_InitSTLGeometry(geom);
        if (r != NG_OK) { fail(out, "Netgen does not accept the surface (is it closed and turned outwards?)", (int)r); break; }
        at_stage(&stage, "finding the edges of the surface");
        mesh = Ng_NewMesh();
        Ng_Meshing_Parameters mp;
        mp.maxh = maxh;
        mp.uselocalh = 1;
        mp.grading = grading;
        mp.elementsperedge = 2.0;
        mp.elementspercurve = 2.0;
        mp.closeedgeenable = 0;
        mp.closeedgefact = 2.0;
        mp.optsteps_2d = optsteps;
        mp.optsteps_3d = optsteps;
        mp.fineness = 0.5;
        r = Ng_STL_MakeEdges(geom, mesh, &mp);
        if (r != NG_OK) { fail(out, "Netgen could not find the edges of the surface", (int)r); break; }
        for (int i = 0; i < nlocal; i++) {
            double p[3] = {local[4 * i], local[4 * i + 1], local[4 * i + 2]};
            Ng_RestrictMeshSizePoint(mesh, p, local[4 * i + 3]);
        }
        at_stage(&stage, "meshing the surface");
        r = Ng_STL_GenerateSurfaceMesh(geom, mesh, &mp);
        if (r != NG_OK) { fail(out, "Netgen could not mesh the surface", (int)r); break; }
        at_stage(&stage, "filling the body with tetrahedra");
        r = Ng_GenerateVolumeMesh(mesh, &mp);
        if (r != NG_OK) { fail(out, "Netgen could not fill the body with tetrahedra", (int)r); break; }
        out->np = Ng_GetNP(mesh);
        out->ne = Ng_GetNE(mesh);
        out->points = (double*)std::malloc(sizeof(double) * 3 * (size_t)out->np);
        out->tets = (int*)std::malloc(sizeof(int) * 4 * (size_t)out->ne);
        for (int i = 0; i < out->np; i++) Ng_GetPoint(mesh, i + 1, &out->points[3 * i]);
        for (int e = 0; e < out->ne; e++) {
            int pi[10];
            Ng_GetVolumeElement(mesh, e + 1, pi);
            for (int k = 0; k < 4; k++) out->tets[4 * e + k] = pi[k] - 1;
        }
        status = 0;
    } while (false);
    } catch (const std::exception& e) {
        status = 1;
        std::snprintf(out->err, sizeof out->err, "Netgen stopped while %s: %.160s", stage, e.what());
    } catch (...) {
        status = 1;
        std::snprintf(out->err, sizeof out->err, "Netgen stopped while %s", stage);
    }
    if (status != 0) {
        std::free(out->points);
        std::free(out->tets);
        out->points = nullptr;
        out->tets = nullptr;
    }
    try {
        if (mesh) Ng_DeleteMesh(mesh);
        Ng_Exit();
    } catch (...) {
    }
    std::cout.rdbuf(old_out);
    std::cerr.rdbuf(old_err);
    return status;
}

void rn_free(RnMesh* m) {
    std::free(m->points);
    std::free(m->tets);
    m->points = nullptr;
    m->tets = nullptr;
}

} // extern "C"
