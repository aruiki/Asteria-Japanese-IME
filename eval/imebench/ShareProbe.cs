// 入力モードの共有の確認: 窓 A でオン/オフしてから窓 B をクリックし、B の IME の状態を読む。
// 使い方: ShareProbe.exe <clsid> <profile> <out.txt>   (pad <x> <y> <name> は内部用)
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
  [PreserveSig] int ActivateProfile(uint t, ushort l, ref Guid c, ref Guid p, IntPtr h, uint f);
}

static class N {
  [StructLayout(LayoutKind.Sequential)]
  public struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)]
  public struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)]
  public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public MOUSEINPUT mi; [FieldOffset(8)] public KEYBDINPUT ki; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("imm32.dll")] public static extern IntPtr ImmGetDefaultIMEWnd(IntPtr h);
  public static void Click(int x, int y) {
    SetCursorPos(x, y); Thread.Sleep(80);
    var a = new INPUT[2];
    a[0].type = 0; a[0].mi.flags = 2; a[1].type = 0; a[1].mi.flags = 4;
    SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
  }
  public static void Key(ushort vk) {
    var a = new INPUT[2];
    a[0].type = 1; a[0].ki.vk = vk; a[1].type = 1; a[1].ki.vk = vk; a[1].ki.flags = 2;
    SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
  }
  // 前面の窓の IME のオン/オフ(IMC_GETOPENSTATUS)。
  public static int Open() {
    IntPtr ime = ImmGetDefaultIMEWnd(GetForegroundWindow());
    return (int)SendMessageW(ime, 0x283, (IntPtr)5, IntPtr.Zero);
  }
}

static class P {
  static Guid clsid, profile;
  static void Activate() {
    var mgr = (ITfInputProcessorProfileMgr)Activator.CreateInstance(
        Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
    mgr.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 | 0x4 | 0x1);
  }
  [STAThread] static void Main(string[] a) {
    clsid = new Guid(a[0]); profile = new Guid(a[1]);
    if (a.Length > 3 && a[2] == "pad") {
      var f = new Form { Text = "pad" + a[5], StartPosition = FormStartPosition.Manual,
                         Location = new Point(int.Parse(a[3]), int.Parse(a[4])), Width = 400, Height = 120, TopMost = true };
      var box = new TextBox { Dock = DockStyle.Fill };
      f.Controls.Add(box);
      f.Shown += (s, e) => Activate();
      Application.Run(f); return;
    }
    string exe = Application.ExecutablePath;
    var pa = Process.Start(exe, a[0] + " " + a[1] + " pad 100 100 A");
    var pb = Process.Start(exe, a[0] + " " + a[1] + " pad 600 100 B");
    Thread.Sleep(2500);
    var r = new StringBuilder();
    int ok = 0, total = 0;
    // (どちらの窓で, 押すキー, 期待するオン/オフ)
    for (int i = 0; i < 4; i++) {
      foreach (var step in new[] { new { from = 0, vk = (ushort)0x16, want = 1 }, new { from = 1, vk = (ushort)0x1A, want = 0 },
                                   new { from = 1, vk = (ushort)0x16, want = 1 }, new { from = 0, vk = (ushort)0x1A, want = 0 } }) {
        int fx = step.from == 0 ? 250 : 750, tx = step.from == 0 ? 750 : 250;
        N.Click(fx, 160); Thread.Sleep(600);
        N.Key(step.vk); Thread.Sleep(600);
        int src = N.Open();
        N.Click(tx, 160); Thread.Sleep(900);
        int dst = N.Open();
        bool good = src == step.want && dst == step.want;
        total++; if (good) ok++;
        r.AppendLine((step.from == 0 ? "A" : "B") + (step.want == 1 ? " on" : " off") + " -> " + (step.from == 0 ? "B" : "A") +
                     ": src=" + src + " dst=" + dst + (good ? " ok" : " NG"));
      }
    }
    r.Insert(0, "ok " + ok + "/" + total + "\n");
    try { pa.Kill(); } catch (Exception) { }
    try { pb.Kill(); } catch (Exception) { }
    File.WriteAllText(a[2], r.ToString());
  }
}
