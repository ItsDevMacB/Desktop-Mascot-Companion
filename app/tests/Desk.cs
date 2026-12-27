// What live.ps1 needs to look at the desktop and to touch it as a person would.
// Compiled by PowerShell 5, which only knows C# 5.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;

public struct Box { public int Left, Top, Right, Bottom; }

public static class Desk {
  delegate bool Each(IntPtr window, IntPtr more);
  struct BarData { public int Size; public IntPtr Window; public uint Message, Edge; public Box Rect; public IntPtr State; }
  struct IconId { public int Size; public IntPtr Window; public uint Id; public Guid Guid; }
  struct Label { public IntPtr Sid; public int Kind; }
  struct Started { public IntPtr Process, Thread; public int Id, ThreadId; }
  struct Startup {
    public int Size; public IntPtr A, B, C; public int D, E, F, G, H, I, J, K; public short L, M; public IntPtr N, O, P, Q;
  }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
    public short Spec, Driver, Size, Extra; public int Fields, X, Y, Turn, Fixed;
    public short Color, Duplex, YRes, Option, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
    public short LogPixels; public int Bits, Width, Height, Flags, Rate, A, B, C, D, E, F, G, H;
  }
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr kind);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr more);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr window);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int room);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder text, int room);
  [DllImport("user32.dll")] static extern IntPtr GetWindowLongPtrW(IntPtr window, int which);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Box box);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int which);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint what, uint x, uint y, int data, UIntPtr more);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr w, string l, uint how, uint wait, IntPtr answer);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int which, ref Mode mode);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode mode, int how);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint what, int number, IntPtr more, uint how);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint rights, bool inherit, int process);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, uint rights, out IntPtr token);
  [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr token, int which, IntPtr answer, int room, out int length);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(IntPtr token, int which, ref Label label, int length);
  [DllImport("advapi32.dll", SetLastError = true, EntryPoint = "SetTokenInformation")] static extern bool SetTokenPointer(IntPtr token, int which, ref IntPtr value, int length);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool CreateRestrictedToken(IntPtr token, uint how, int a, IntPtr b, int c, IntPtr d, int e, IntPtr f, out IntPtr plain);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode)] static extern bool ConvertStringSidToSidW(string text, out IntPtr sid);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string text, int revision, out IntPtr descriptor, IntPtr size);
  [DllImport("advapi32.dll")] static extern bool GetSecurityDescriptorDacl(IntPtr descriptor, out bool isThere, out IntPtr list, out bool isDefault);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern bool CreateProcessAsUserW(IntPtr token, string program, StringBuilder line, IntPtr a, IntPtr b, bool inherit, uint how, IntPtr environment, string folder, ref Startup startup, out Started started);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid, int which);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
  [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint message, ref BarData data);
  [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Box box);

  // From here on, places and sizes are the real ones, whatever the scale.
  public static void SeePixels() { SetThreadDpiAwarenessContext((IntPtr)(-4)); }

  static string Class(IntPtr window) { var name = new StringBuilder(128); GetClassNameW(window, name, 128); return name.ToString(); }

  // The pet: 0 is its drawing, 1 its senses, 2 what is grabbed and 3 the menu.
  static IntPtr Pet(int role) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((window, more) => {
      if (Class(window) != "DeskBuddy" || GetWindowLongPtrW(window, -21).ToInt64() != role) return true;
      found = window; return false;
    }, IntPtr.Zero);
    return found;
  }
  public static bool Seen(int role) { var window = Pet(role); return window != IntPtr.Zero && IsWindowVisible(window); }
  public static Box Where(int role) { Box box; GetWindowRect(Pet(role), out box); return box; }
  // Whether it has its icon by the clock, and where.
  public static bool HasIcon() { Box box; return FindIcon(out box); }
  public static Box Icon() { Box box; FindIcon(out box); return box; }
  static bool FindIcon(out Box box) {
    var id = new IconId(); id.Size = Marshal.SizeOf(id); id.Window = Pet(1); id.Id = 1;
    return Shell_NotifyIconGetRect(ref id, out box) == 0;
  }

  // The one in sight of that class, or nothing: "#32768" is a menu, "#32770" a dialog and "Shell_TrayWnd" the
  // taskbar.
  public static string Open(string name) {
    string found = "";
    EnumWindows((window, more) => {
      if (IsWindowVisible(window) && Class(window) == name) found = About(window);
      return found == "";
    }, IntPtr.Zero);
    return found;
  }
  public static string Front() { return About(GetForegroundWindow()); }
  static string About(IntPtr window) {
    Box box; int process; GetWindowRect(window, out box); GetWindowThreadProcessId(window, out process);
    var title = new StringBuilder(200); GetWindowTextW(window, title, 200);
    return string.Format("[{0}] '{1}' of {2}, {3},{4} {5}x{6} style {7:X8} zoomed {8}", Class(window), title, process, box.Left,
      box.Top, box.Right - box.Left, box.Bottom - box.Top, GetWindowLongPtrW(window, -16).ToInt64(), IsZoomed(window));
  }
  public static int Width() { return GetSystemMetrics(0); }
  public static int Height() { return GetSystemMetrics(1); }
  public static void Point(double x, double y) { SetCursorPos((int)x, (int)y); }
  // 2 and 4 press and release the left button; 8 and 16, the right one.
  public static void Button(uint what) { mouse_event(what, 0, 0, 0, UIntPtr.Zero); }
  public static void Wheel(int notches) { mouse_event(0x800, 0, 0, notches * 120, UIntPtr.Zero); }
  public static void HideTaskbar(bool isHidden) {
    var data = new BarData(); data.Size = Marshal.SizeOf(data); data.State = (IntPtr)(isHidden ? 1 : 2);
    SHAppBarMessage(10, ref data);
  }

  public static string[] Modes() {
    var list = new List<string>(); var mode = new Mode(); mode.Size = (short)Marshal.SizeOf(mode);
    for (int i = 0; EnumDisplaySettingsW(null, i, ref mode); i++) {
      var name = mode.Width + "x" + mode.Height; if (!list.Contains(name)) list.Add(name);
    }
    return list.ToArray();
  }
  // Until the session is over. Zero is that it could.
  public static int Resize(int width, int height) {
    var mode = new Mode(); mode.Size = (short)Marshal.SizeOf(mode); mode.Width = width; mode.Height = height;
    mode.Fields = 0x80000 | 0x100000;
    return ChangeDisplaySettingsW(ref mode, 0);
  }
  // Steps from the scale that Windows recommends: 1 is the next one, usually 125 %. Undocumented, but it is
  // what its own settings do.
  public static bool Rescale(int steps) { return SystemParametersInfoW(0x9F, steps, IntPtr.Zero, 1); }
  // Starts a program as Windows does for an administrator who has not asked for more: without the group, and
  // with the rights of anybody. Gives the number of the process, or the error as a negative one.
  public static int StartPlain(string line, string folder) {
    IntPtr plain = Plain(), no = IntPtr.Zero; var started = new Started(); var startup = new Startup(); startup.Size = Marshal.SizeOf(startup);
    bool isDone = plain != no && CreateProcessAsUserW(plain, null, new StringBuilder(line), no, no, false, 0x10, no, folder, ref startup, out started);
    return isDone ? started.Id : -Marshal.GetLastWin32Error();
  }
  static IntPtr Plain() {
    IntPtr own, plain, medium, user, descriptor, list, no = IntPtr.Zero; bool isThere, isDefault;
    if (!OpenProcessToken(GetCurrentProcess(), 0x8B, out own) || !CreateRestrictedToken(own, 4, 0, no, 0, no, 0, no, out plain)) return no;
    string me = WindowsIdentity.GetCurrent().User.Value;
    ConvertStringSidToSidW("S-1-16-8192", out medium); ConvertStringSidToSidW(me, out user);
    var label = new Label(); label.Sid = medium; label.Kind = 0x20;
    // What it makes is for the user. For the group, as it was, the program itself could not open it again, and
    // plenty of them do not even start.
    ConvertStringSecurityDescriptorToSecurityDescriptorW("D:(A;;GA;;;SY)(A;;GA;;;" + me + ")", 1, out descriptor, no);
    GetSecurityDescriptorDacl(descriptor, out isThere, out list, out isDefault);
    bool isDone = SetTokenInformation(plain, 25, ref label, Marshal.SizeOf(label) + 12)
      && SetTokenPointer(plain, 4, ref user, IntPtr.Size) && SetTokenPointer(plain, 6, ref list, IntPtr.Size);
    return isDone ? plain : no;
  }
  // How much a program may do: 8192 is what a plain user can, and 12288, an administrator.
  public static int Rights(int process) {
    IntPtr handle = OpenProcess(0x1000, false, process), token, label = Marshal.AllocHGlobal(256); int length;
    if (!OpenProcessToken(handle, 8, out token) || !GetTokenInformation(token, 25, label, 256, out length)) return 0;
    var sid = Marshal.ReadIntPtr(label);
    return Marshal.ReadInt32(GetSidSubAuthority(sid, Marshal.ReadByte(GetSidSubAuthorityCount(sid)) - 1));
  }
  // Tells everybody that something in the settings has changed.
  public static void Announce(string what) { SendMessageTimeoutW((IntPtr)0xFFFF, 0x1A, IntPtr.Zero, what, 2, 2000, IntPtr.Zero); }
}
