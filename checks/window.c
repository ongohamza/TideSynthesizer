#include <stdio.h>
#include <windows.h>
static DWORD pid;
static HWND synth;
static BOOL CALLBACK probe(HWND h, LPARAM p) {
  DWORD owner;
  GetWindowThreadProcessId(h, &owner);
  RECT r;
  GetClientRect(h, &r);
  if (owner == pid && IsWindowVisible(h) && r.right >= 300 && r.bottom >= 250) {
    char s[256] = {0};
    GetWindowTextA(h, s, sizeof s);
    printf("Visible standalone window '%s' %ld x %ld\n", s, r.right, r.bottom);
    synth = h;
    return FALSE;
  }
  return TRUE;
}
int main(int argc, char **argv) {
  if (argc != 2)
    return 2;
  STARTUPINFOA si = {sizeof(si)};
  PROCESS_INFORMATION pi = {0};
  char cmd[4096];
  snprintf(cmd, sizeof cmd, "\"%s\" --backend dummy", argv[1]);
  if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE,
                      CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW, NULL, NULL,
                      &si, &pi))
    return 3;
  pid = pi.dwProcessId;
  for (int i = 0; i < 100 && !synth; i++) {
    Sleep(100);
    EnumWindows(probe, 0);
    if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0)
      break;
  }
  if (synth)
    PostMessageA(synth, WM_CLOSE, 0, 0);
  if (WaitForSingleObject(pi.hProcess, 2000) == WAIT_TIMEOUT)
    TerminateProcess(pi.hProcess, 0);
  return synth ? 0 : 4;
}
