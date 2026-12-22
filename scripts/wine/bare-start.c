/* Copyright (c) 2026 Rolid spol. s r.o.
   SPDX-License-Identifier: AGPL-3.0-only
   Starts a program as a double click in Explorer does: without standard handles ("null"), or with handles that are not valid ("invalid"). For the tests under Wine (R3-7).
   Build: x86_64-w64-mingw32-gcc -o bare-start.exe bare-start.c    Use: bare-start.exe null|invalid "the whole command line" */
#include <stdio.h>
#include <string.h>
#include <windows.h>

int main(int argc, char **argv)
{
    if (argc != 3)
        return 2;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = si.hStdOutput = si.hStdError = strcmp(argv[1], "invalid") ? NULL : INVALID_HANDLE_VALUE;
    if (!CreateProcessA(NULL, argv[2], NULL, NULL, FALSE, DETACHED_PROCESS, NULL, NULL, &si, &pi)) {
        printf("CreateProcess: %lu\n", GetLastError());
        return 3;
    }
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(pi.hProcess, &code);
    return (int)code;
}
