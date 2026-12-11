// #308 の再現: 入力欄を一度非アクティブにし、別プロセスの窓をクリックしてから戻ってクリックする。
// 入力欄に届いたマウスのメッセージと選択の長さを記録する。
// 使い方: DblClickProbe.exe <clsid> <profile> <out.txt>   / DblClickProbe.exe dummy
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

[ComImport, Guid("71C6E74C-0F28-11D8-A82A-00065B84435C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfInputProcessorProfileMgr {
  [PreserveSig] int ActivateProfile(uint dwProfileType, ushort langid, ref Guid clsid, ref Guid guidProfile,
                                    IntPtr hkl, uint dwFlags);
}

static class N {
  [StructLayout(LayoutKind.Sequential)]
  public struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)]
  public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  public static void Click(int x, int y) {
    SetCursorPos(x, y); Thread.Sleep(80);
    var a = new INPUT[2];
    a[0].type = 0; a[0].mi.flags = 2;
    a[1].type = 0; a[1].mi.flags = 4;
    SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
  }
}

class LogBox : TextBox {
  public readonly StringBuilder Log = new StringBuilder();
  public static string Mode = "";
  [DllImport("imm32.dll")] static extern IntPtr ImmGetContext(IntPtr h);
  [DllImport("imm32.dll")] static extern bool ImmReleaseContext(IntPtr h, IntPtr c);
  [DllImport("imm32.dll")] static extern bool ImmSetOpenStatus(IntPtr c, bool o);
  [DllImport("imm32.dll")] static extern bool ImmGetConversionStatus(IntPtr c, out uint cv, out uint st);
  [DllImport("imm32.dll")] static extern bool ImmSetConversionStatus(IntPtr c, uint cv, uint st);
  [DllImport("user32.dll")] static extern int GetMessageTime();
  protected override void WndProc(ref Message m) {
    if (m.Msg == 0x7 && Mode != "") {  // WM_SETFOCUS
      IntPtr c = ImmGetContext(Handle);
      if (c != IntPtr.Zero) {
        uint cv, st; ImmGetConversionStatus(c, out cv, out st);
        if (Mode.Contains("conv")) ImmSetConversionStatus(c, cv, st);
        if (Mode.Contains("open")) ImmSetOpenStatus(c, false);
        ImmReleaseContext(Handle, c);
        Log.Append("SYNC ");
      }
    }
    string t = "@" + (GetMessageTime() % 100000) + "(" + (m.LParam.ToInt64() & 0xffff) + ") ";
    if (m.Msg == 0x201) Log.Append("DOWN" + t);
    if (m.Msg == 0x202) Log.Append("UP" + t);
    if (m.Msg == 0x203) Log.Append("DBLCLK" + t);
    if (m.Msg == 0x21) Log.Append("MOUSEACT ");
    if (m.Msg == 0x7) Log.Append("SETFOCUS ");
    if (m.Msg == 0x8) Log.Append("KILLFOCUS ");
    base.WndProc(ref m);
  }
}

class Probe : Form {
  readonly LogBox box = new LogBox();
  readonly string[] args;
  public Probe(string[] a) {
    args = a; Text = "DblClickProbe"; StartPosition = FormStartPosition.Manual;
    Location = new Point(100, 100); Width = 700; Height = 120; TopMost = true;
    box.Dock = DockStyle.Fill; box.Font = new Font("Consolas", 16);
    box.Text = "aaaaaaaaaaaaaaa bbbbbbbbbbbbbbb";
    Controls.Add(box);
    Shown += (s, e) => {
      Guid clsid = new Guid(args[0]), profile = new Guid(args[1]);
      var mgr = (ITfInputProcessorProfileMgr)Activator.CreateInstance(
          Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
      int hr = mgr.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 | 0x4 | 0x1);
      box.Log.Append("activate=0x" + hr.ToString("x") + " | ");
      new Thread(Run) { IsBackground = true }.Start();
    };
  }
  T Ui<T>(Func<T> f) { return (T)Invoke(f); }
  void Run() {
    var dummy = Process.Start(Application.ExecutablePath, "dummy");
    Thread.Sleep(1500);
    Point p = Ui(() => box.PointToScreen(new Point(60, 15)));
    var result = new StringBuilder();
    for (int i = 0; i < 12; i++) {
      N.Click(p.X, p.Y); Thread.Sleep(700);            // 入力欄を使う
      Ui(() => { box.Log.Clear(); return 0; });
      N.Click(300, 400); Thread.Sleep(1200);           // 別プロセスの窓をクリック(非アクティブに)
      N.Click(p.X + 40, p.Y); Thread.Sleep(900);       // 戻ってクリック
      string wins = VisibleWindows();
      string line = wins + Ui(() => "round " + i + ": msgs=[" + box.Log.ToString().Trim() + "] sel=" + box.SelectionLength);
      result.AppendLine(line);
    }
    try { dummy.Kill(); } catch (Exception) { }
    File.WriteAllText(args[2], result.ToString());
    Ui(() => { Close(); return 0; });
  }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  static string VisibleWindows() {
    var sb = new StringBuilder();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      uint pid; GetWindowThreadProcessId(h, out pid);
      string name = ""; try { name = Process.GetProcessById((int)pid).ProcessName; } catch (Exception) { }
      if (name.StartsWith("mozc") || name.StartsWith("Asteria") || name.StartsWith("asteria")) {
        var c = new StringBuilder(128); GetClassNameW(h, c, 128); sb.Append("[win " + name + ":" + c + "] ");
      }
      return true;
    }, IntPtr.Zero);
    return sb.ToString();
  }
  [STAThread] static void Main(string[] a) {
    if (a.Length == 1 && a[0] == "dummy") {
      var f = new Form { Text = "dummy", StartPosition = FormStartPosition.Manual,
                         Location = new Point(150, 300), Width = 400, Height = 250, TopMost = true };
      Application.Run(f); return;
    }
    if (a.Length > 3) LogBox.Mode = a[3];
    Application.Run(new Probe(a));
  }
}
