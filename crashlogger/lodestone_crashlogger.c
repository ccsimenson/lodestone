#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dbghelp.h>
#include <shlobj.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    uint32_t dataVersion;
    uint32_t pluginVersion;
    char     name[256];
    char     author[256];
    char     supportEmail[252];
    uint32_t versionIndependenceEx;
    uint32_t versionIndependence;
    uint32_t compatibleVersions[16];
    uint32_t seVersionRequired;
} SKSEPluginVersionData;

__declspec(dllexport) const SKSEPluginVersionData SKSEPlugin_Version = {
    1,
    1,
    "LodestoneCrashLogger",
    "Lodestone",
    "",
    2,
    4,
    { 0x01070680u, 0 },
    0
};

static volatile LONG g_crash_logged = 0;

static bool is_fatal_exception(DWORD code) {
    switch (code) {
        case EXCEPTION_ACCESS_VIOLATION:
        case EXCEPTION_IN_PAGE_ERROR:
        case EXCEPTION_ILLEGAL_INSTRUCTION:
        case EXCEPTION_PRIV_INSTRUCTION:
        case EXCEPTION_INT_DIVIDE_BY_ZERO:
        case EXCEPTION_ARRAY_BOUNDS_EXCEEDED:
        case EXCEPTION_STACK_OVERFLOW:
            return true;
        default:
            return false;
    }
}

static const char* exception_name(DWORD code) {
    switch (code) {
        case EXCEPTION_ACCESS_VIOLATION:      return "EXCEPTION_ACCESS_VIOLATION";
        case EXCEPTION_IN_PAGE_ERROR:         return "EXCEPTION_IN_PAGE_ERROR";
        case EXCEPTION_ILLEGAL_INSTRUCTION:   return "EXCEPTION_ILLEGAL_INSTRUCTION";
        case EXCEPTION_PRIV_INSTRUCTION:      return "EXCEPTION_PRIV_INSTRUCTION";
        case EXCEPTION_INT_DIVIDE_BY_ZERO:    return "EXCEPTION_INT_DIVIDE_BY_ZERO";
        case EXCEPTION_ARRAY_BOUNDS_EXCEEDED: return "EXCEPTION_ARRAY_BOUNDS_EXCEEDED";
        case EXCEPTION_STACK_OVERFLOW:        return "EXCEPTION_STACK_OVERFLOW";
        default:                              return "EXCEPTION_UNKNOWN";
    }
}

static void format_addr(DWORD64 addr, char* out, size_t out_sz) {
    HMODULE hMod = NULL;
    if (GetModuleHandleExA(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (LPCSTR)(uintptr_t)addr,
            &hMod) && hMod != NULL) {
        char modPath[MAX_PATH];
        DWORD len = GetModuleFileNameA(hMod, modPath, MAX_PATH);
        if (len > 0) {
            const char* base = strrchr(modPath, '\\');
            base = base ? base + 1 : modPath;
            DWORD64 offset = addr - (DWORD64)(uintptr_t)hMod;
            snprintf(out, out_sz, "%s+0x%llX (0x%016llX)", base, (unsigned long long)offset, (unsigned long long)addr);
            return;
        }
    }
    snprintf(out, out_sz, "0x%016llX", (unsigned long long)addr);
}

static LONG CALLBACK lodestone_veh(PEXCEPTION_POINTERS ep) {
    if (!ep || !ep->ExceptionRecord || !ep->ContextRecord) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    DWORD code = ep->ExceptionRecord->ExceptionCode;
    if (!is_fatal_exception(code)) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    if (InterlockedCompareExchange(&g_crash_logged, 1, 0) != 0) {
        return EXCEPTION_CONTINUE_SEARCH;
    }

    char docs[MAX_PATH] = {0};
    if (SHGetFolderPathA(NULL, CSIDL_PERSONAL, NULL, SHGFP_TYPE_CURRENT, docs) != S_OK) {
        return EXCEPTION_CONTINUE_SEARCH;
    }

    char skse_dir[MAX_PATH];
    snprintf(skse_dir, sizeof(skse_dir), "%s\\My Games\\Skyrim Special Edition\\SKSE", docs);
    CreateDirectoryA(skse_dir, NULL);

    SYSTEMTIME st;
    GetLocalTime(&st);
    char log_path[MAX_PATH];
    snprintf(
        log_path,
        sizeof(log_path),
        "%s\\LodestoneCrash-%04d%02d%02d-%02d%02d%02d.log",
        skse_dir,
        st.wYear, st.wMonth, st.wDay,
        st.wHour, st.wMinute, st.wSecond
    );

    FILE* fp = fopen(log_path, "w");
    if (!fp) {
        return EXCEPTION_CONTINUE_SEARCH;
    }

    char fault_loc[320];
    format_addr((DWORD64)(uintptr_t)ep->ExceptionRecord->ExceptionAddress, fault_loc, sizeof(fault_loc));

    fprintf(fp, "Lodestone Native CrashLogger v1.0 (Skyrim SE 1.7.104.0)\n");
    fprintf(fp, "Timestamp: %04d-%02d-%02d %02d:%02d:%02d\n",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
    fprintf(fp, "Exception: %s (0x%08lX)\n", exception_name(code), (unsigned long)code);
    fprintf(fp, "Faulting Address: %s\n", fault_loc);
    if (code == EXCEPTION_ACCESS_VIOLATION && ep->ExceptionRecord->NumberParameters >= 2) {
        ULONG_PTR rw = ep->ExceptionRecord->ExceptionInformation[0];
        ULONG_PTR target = ep->ExceptionRecord->ExceptionInformation[1];
        fprintf(fp, "Access Violation: %s 0x%016llX\n",
                rw == 0 ? "READ" : (rw == 1 ? "WRITE" : "EXEC"),
                (unsigned long long)target);
    }

    PCONTEXT c = ep->ContextRecord;
    fprintf(fp, "\nRegisters:\n");
    fprintf(fp, "  RIP: 0x%016llX  RSP: 0x%016llX  RBP: 0x%016llX\n",
            (unsigned long long)c->Rip, (unsigned long long)c->Rsp, (unsigned long long)c->Rbp);
    fprintf(fp, "  RAX: 0x%016llX  RBX: 0x%016llX  RCX: 0x%016llX  RDX: 0x%016llX\n",
            (unsigned long long)c->Rax, (unsigned long long)c->Rbx,
            (unsigned long long)c->Rcx, (unsigned long long)c->Rdx);
    fprintf(fp, "  RSI: 0x%016llX  RDI: 0x%016llX  R8 : 0x%016llX  R9 : 0x%016llX\n",
            (unsigned long long)c->Rsi, (unsigned long long)c->Rdi,
            (unsigned long long)c->R8,  (unsigned long long)c->R9);

    fprintf(fp, "\nCall Stack:\n");
    CONTEXT ctx_copy = *c;
    STACKFRAME64 frame;
    ZeroMemory(&frame, sizeof(frame));
    frame.AddrPC.Offset = ctx_copy.Rip;
    frame.AddrPC.Mode = AddrModeFlat;
    frame.AddrFrame.Offset = ctx_copy.Rbp;
    frame.AddrFrame.Mode = AddrModeFlat;
    frame.AddrStack.Offset = ctx_copy.Rsp;
    frame.AddrStack.Mode = AddrModeFlat;

    HANDLE hProc = GetCurrentProcess();
    HANDLE hThread = GetCurrentThread();
    SymInitialize(hProc, NULL, TRUE);
    for (int i = 0; i < 32; i++) {
        if (!StackWalk64(
                IMAGE_FILE_MACHINE_AMD64,
                hProc,
                hThread,
                &frame,
                &ctx_copy,
                NULL,
                SymFunctionTableAccess64,
                SymGetModuleBase64,
                NULL)) {
            break;
        }
        if (frame.AddrPC.Offset == 0) {
            break;
        }
        char loc[320];
        format_addr(frame.AddrPC.Offset, loc, sizeof(loc));
        fprintf(fp, "  [%2d] %s\n", i, loc);
    }

    fflush(fp);
    fclose(fp);

    // Always continue search so CrashLogger.dll (if loaded) and Proton SEH still run.
    return EXCEPTION_CONTINUE_SEARCH;
}

__declspec(dllexport) bool SKSEPlugin_Load(const void* skse) {
    (void)skse;
    AddVectoredExceptionHandler(1, lodestone_veh);
    return true;
}
