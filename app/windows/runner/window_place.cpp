#include "window_place.h"

#include <cstdio>
#include <string>

namespace {

// Smaller than this is not worth coming back to.
constexpr LONG kLeastWidth = 320;
constexpr LONG kLeastHeight = 240;
// Windows counts an unseen border as part of the window, so a window snapped to
// an edge reaches a little past the screen.
constexpr LONG kBorder = 32;
// How much of the title bar must be on a screen to drag the window by.
constexpr LONG kGripWidth = 120;
constexpr LONG kGripHeight = 32;

std::wstring Variable(const wchar_t* name) {
  wchar_t value[1024];
  DWORD length = ::GetEnvironmentVariableW(name, value, 1024);
  return length > 0 && length < 1024 ? std::wstring(value, length)
                                     : std::wstring();
}

// The engine's folder: SHACKLINE_DATA_DIR for tests, else %APPDATA%\Shackline.
std::wstring PlaceFile() {
  std::wstring folder = Variable(L"SHACKLINE_DATA_DIR");
  if (folder.empty()) {
    folder = Variable(L"APPDATA");
    if (folder.empty()) {
      return folder;
    }
    folder += L"\\Shackline";
  }
  ::CreateDirectoryW(folder.c_str(), nullptr);
  return folder + L"\\window.txt";
}

bool Monitor(HMONITOR monitor, MONITORINFO* info) {
  info->cbSize = sizeof(MONITORINFO);
  return ::GetMonitorInfoW(monitor, info) != 0;
}

bool Fits(const RECT& place) {
  LONG width = place.right - place.left;
  LONG height = place.bottom - place.top;
  if (width < kLeastWidth || height < kLeastHeight ||
      width > ::GetSystemMetrics(SM_CXVIRTUALSCREEN) + kBorder) {
    return false;
  }
  RECT title = {place.left, place.top, place.right, place.top + kGripHeight};
  HMONITOR monitor = ::MonitorFromRect(&title, MONITOR_DEFAULTTONULL);
  MONITORINFO info;
  if (!monitor || !Monitor(monitor, &info)) {
    return false;
  }
  RECT seen;
  return ::IntersectRect(&seen, &title, &info.rcWork) &&
         seen.right - seen.left >= kGripWidth &&
         seen.bottom - seen.top >= kGripHeight / 2 &&
         height <= info.rcWork.bottom - info.rcWork.top + kBorder;
}

}  // namespace

void SaveWindowPlace(HWND window) {
  if (!::IsWindowVisible(window)) {
    return;
  }
  WINDOWPLACEMENT placement = {sizeof(WINDOWPLACEMENT)};
  if (!::GetWindowPlacement(window, &placement)) {
    return;
  }
  bool minimized = ::IsIconic(window) != 0;
  bool maximized = minimized ? (placement.flags & WPF_RESTORETOMAXIMIZED) != 0
                             : ::IsZoomed(window) != 0;
  RECT place;
  if (!minimized && !maximized) {
    // Where it really is, snapped to a side or not.
    if (!::GetWindowRect(window, &place)) {
      return;
    }
  } else {
    // Where it goes back to. Windows gives this measured from the work area,
    // which differs from the screen when the taskbar is at the top or left.
    place = placement.rcNormalPosition;
    MONITORINFO info;
    if (Monitor(::MonitorFromRect(&place, MONITOR_DEFAULTTONEAREST), &info)) {
      ::OffsetRect(&place, info.rcWork.left - info.rcMonitor.left,
                   info.rcWork.top - info.rcMonitor.top);
    }
  }
  std::wstring path = PlaceFile();
  FILE* file = nullptr;
  if (path.empty() || _wfopen_s(&file, path.c_str(), L"w") != 0 || !file) {
    return;
  }
  fprintf_s(file, "%ld %ld %ld %ld %d\n", place.left, place.top,
            place.right - place.left, place.bottom - place.top,
            maximized ? 1 : 0);
  fclose(file);
}

int RestoreWindowPlace(HWND window) {
  std::wstring path = PlaceFile();
  FILE* file = nullptr;
  if (path.empty() || _wfopen_s(&file, path.c_str(), L"r") != 0 || !file) {
    return SW_SHOWNORMAL;
  }
  long left, top, width, height;
  int maximized;
  int read = fscanf_s(file, "%ld %ld %ld %ld %d", &left, &top, &width, &height,
                      &maximized);
  fclose(file);
  // The bounds keep the sums below from overflowing on a damaged file.
  if (read != 5 || left < -100000 || left > 100000 || top < -100000 ||
      top > 100000 || width < 0 || width > 100000 || height < 0 ||
      height > 100000) {
    return SW_SHOWNORMAL;
  }
  RECT place = {left, top, left + width, top + height};
  if (!Fits(place)) {
    return SW_SHOWNORMAL;
  }
  // Twice: moving to a screen with other scaling makes Windows resize the window
  // on the way, and the second call sets it right.
  for (int i = 0; i < 2; ++i) {
    ::SetWindowPos(window, nullptr, left, top, width, height,
                   SWP_NOZORDER | SWP_NOACTIVATE);
  }
  return maximized ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL;
}
