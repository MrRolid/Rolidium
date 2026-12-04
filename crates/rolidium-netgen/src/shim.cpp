// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
// A C interface to the STL path of nglib (the library of the mesh generator Netgen, LGPL-2.1, linked statically; D121). One call meshes a closed triangle surface.
#include <cstdio>
#include <cstdlib>
#include <cstring>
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

static void fail(RnMesh* out, const char* what, int code) {
    std::snprintf(out->err, sizeof out->err, "%s (code %d)", what, code);
}

// tris: 9 numbers per triangle (outward, counter-clockwise); local: 4 numbers per place (x, y, z, size); returns 0 when it worked
int rn_mesh(const double* tris, int ntri, double maxh, double grading, const double* local, int nlocal, int optsteps, RnMesh* out) {
    std::memset(out, 0, sizeof *out);
    std::lock_guard<std::mutex> guard(g_lock);
    std::streambuf* old_out = std::cout.rdbuf(nullptr);
    std::streambuf* old_err = std::cerr.rdbuf(nullptr);
    int status = 1;
    Ng_Init();
    Ng_STL_Geometry* geom = Ng_STL_NewGeometry();
    Ng_Mesh* mesh = nullptr;
    do {
        for (int i = 0; i < ntri; i++) {
            Ng_STL_AddTriangle(geom, const_cast<double*>(&tris[9 * i]), const_cast<double*>(&tris[9 * i + 3]), const_cast<double*>(&tris[9 * i + 6]), nullptr);
        }
        Ng_Result r = Ng_STL_InitSTLGeometry(geom);
        if (r != NG_OK) { fail(out, "Netgen does not accept the surface (is it closed and turned outwards?)", (int)r); break; }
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
        r = Ng_STL_GenerateSurfaceMesh(geom, mesh, &mp);
        if (r != NG_OK) { fail(out, "Netgen could not mesh the surface", (int)r); break; }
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
    if (mesh) Ng_DeleteMesh(mesh);
    Ng_Exit();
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
