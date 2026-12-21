// 実際の IME(TSF)で、打鍵と Space の待ちを測る(2026-12-21、docs/verification/space-latency-20261221.md)。
//
// ImeBench.cs と同じくテキストボックスの窓を開き、指定の IME をこのプロセスで有効にして、読みのローマ字を
// キーとして送る。未確定の文字は TextBox の Text に入らないので、入力欄が受け取る WM_IME_COMPOSITION の
// 時刻で測る。キーごとに「送ってから変換中の文字が変わるまで」、Space では「押してから変換中の文字が
// 読みから変換の結果に変わるまで」と、その後 1 秒の間に最後に変わった時刻。最後は Esc で取り消す
// (確定しないので学習しない)。
//
// 使い方: LatencyProbe.exe <CLSID> <プロファイル GUID> <入力.tsv> <出力.tsv>
//   入力.tsv: 1 行に「番号<TAB>ローマ字<TAB>キーの間隔 ms<TAB>Space までの間 ms<TAB>打ち始める前の休み ms」。
//   出力.tsv: 「番号 間隔 間 休み キー数 キー中央値 キー95% キー最大 Space(ms) 落ち着き(ms) 読み 結果」。
// 計測の間、この PC のキーボード入力を使う(触らない)。Windows Sandbox では SendInput がアプリに届かず測れない。
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

[ComImport, Guid("71C6E74C-0F28-11D8-A82A-00065B84435C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfInputProcessorProfileMgr {
  [PreserveSig] int ActivateProfile(uint dwProfileType, ushort langid, ref Guid clsid, ref Guid guidProfile,
                                    IntPtr hkl, uint dwFlags);
  [PreserveSig] int DeactivateProfile(uint dwProfileType, ushort langid, ref Guid clsid, ref Guid guidProfile,
                                      IntPtr hkl, uint dwFlags);
  [PreserveSig] int GetProfile(uint dwProfileType, ushort langid, ref Guid clsid, ref Guid guidProfile,
                               IntPtr hkl, out TfInputProcessorProfile profile);
  [PreserveSig] int EnumProfiles(ushort langid, out IntPtr enumerator);
  [PreserveSig] int ReleaseInputProcessor(ref Guid clsid, uint dwFlags);
  [PreserveSig] int RegisterProfile(ref Guid clsid, ushort langid, ref Guid guidProfile, IntPtr desc, uint cch,
                                    IntPtr iconFile, uint cchFile, uint iconIndex, IntPtr hklSubstitute,
                                    uint dwPreferredLayout, int enabledByDefault, uint dwFlags);
  [PreserveSig] int UnregisterProfile(ref Guid clsid, ushort langid, ref Guid guidProfile, uint dwFlags);
  [PreserveSig] int GetActiveProfile(ref Guid catid, out TfInputProcessorProfile profile);
}

[StructLayout(LayoutKind.Sequential)]
struct TfInputProcessorProfile {
  public uint dwProfileType; public ushort langid; public Guid clsid; public Guid guidProfile; public Guid catid;
  public IntPtr hklSubstitute; public uint dwCaps; public IntPtr hkl; public uint dwFlags;
}

static class Native {
  [StructLayout(LayoutKind.Sequential)]
  public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)]
  public struct INPUT { public uint type; public KEYBDINPUT ki; public long pad; }
  [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
  [DllImport("user32.dll")] public static extern short VkKeyScanW(char ch);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
  [DllImport("imm32.dll", CharSet = CharSet.Unicode)] public static extern int ImmGetCompositionStringW(IntPtr c, int index, StringBuilder buf, int len);
  [DllImport("imm32.dll")] public static extern IntPtr ImmGetContext(IntPtr h);
  [DllImport("imm32.dll")] public static extern bool ImmReleaseContext(IntPtr h, IntPtr c);
  [DllImport("imm32.dll")] public static extern bool ImmSetOpenStatus(IntPtr c, bool open);
  [DllImport("imm32.dll")] public static extern bool ImmSetConversionStatus(IntPtr c, uint conv, uint sentence);
}

// 変換中の文字(WM_IME_COMPOSITION)を窓のスレッドで読み、文字と時刻を残す入力欄。
// 未確定の文字は Text に入らないので、これで打鍵と Space の応答を測る。
class CompBox : TextBox {
  public string Comp = "";
  public long At;
  public int Count;
  protected override void WndProc(ref Message m) {
    base.WndProc(ref m);
    if (m.Msg == 0x10F || m.Msg == 0x10E) {  // WM_IME_COMPOSITION / WM_IME_ENDCOMPOSITION
      string now = "";
      if (m.Msg == 0x10F) {
        IntPtr c = Native.ImmGetContext(Handle);
        int bytes = Native.ImmGetCompositionStringW(c, 0x8, null, 0);  // GCS_COMPSTR
        if (bytes > 0) {
          var sb = new StringBuilder(bytes / 2 + 1);
          Native.ImmGetCompositionStringW(c, 0x8, sb, bytes);
          now = sb.ToString(0, Math.Min(sb.Length, bytes / 2));
        }
        Native.ImmReleaseContext(Handle, c);
      }
      Volatile.Write(ref Comp, now);
      Volatile.Write(ref At, Stopwatch.GetTimestamp());
      Interlocked.Increment(ref Count);
    }
  }
}

class Probe : Form {
  readonly CompBox box = new CompBox();
  readonly TextBox other = new TextBox();
  readonly string[] args;
  public Probe(string[] a) {
    args = a;
    Text = "LatencyProbe";
    Width = 900; Height = 140;
    TopMost = true;
    box.Dock = DockStyle.Fill;
    box.Font = new System.Drawing.Font("Yu Gothic UI", 14);
    other.Dock = DockStyle.Bottom;
    Controls.Add(box);
    Controls.Add(other);
    Shown += (s, e) => { Activate(); box.Focus(); new Thread(Run) { IsBackground = true }.Start(); };
  }

  static void Key(ushort vk, bool up) {
    var ins = new Native.INPUT[1];
    ins[0].type = 1;
    ins[0].ki.wVk = vk;
    ins[0].ki.wScan = (ushort)Native.MapVirtualKeyW(vk, 0);
    ins[0].ki.dwFlags = up ? 2u : 0u;
    Native.SendInput(1, ins, Marshal.SizeOf(typeof(Native.INPUT)));
  }

  static void Press(ushort vk, bool shift = false) {
    if (shift) Key(0x10, false);
    Key(vk, false);
    Key(vk, true);
    if (shift) Key(0x10, true);
  }

  void EnsureForeground() {
    for (int attempt = 0; attempt < 5; attempt++) {
      IntPtr mine = IntPtr.Zero;
      Invoke((Action)(() => { mine = Handle; }));
      if (Native.GetForegroundWindow() == mine) return;
      Native.keybd_event(0x12, 0, 0, IntPtr.Zero);
      Invoke((Action)(() => { Native.SetForegroundWindow(Handle); Activate(); box.Focus(); }));
      Native.keybd_event(0x12, 0, 2, IntPtr.Zero);
      Thread.Sleep(300);
    }
    throw new Exception("窓を前面にできない");
  }

  // 変換中の文字が prev から変わるまで待ち、押した時刻 pressedAt からの ms を返す。変わらなければ -1。
  double WaitComp(string prev, int startCount, long pressedAt, int limitMs) {
    while ((Stopwatch.GetTimestamp() - pressedAt) * 1000.0 / Stopwatch.Frequency < limitMs) {
      if (Volatile.Read(ref box.Count) != startCount) {
        startCount = Volatile.Read(ref box.Count);
        if (Volatile.Read(ref box.Comp) != prev) {
          return (Volatile.Read(ref box.At) - pressedAt) * 1000.0 / Stopwatch.Frequency;
        }
      }
      Thread.Sleep(1);
    }
    return -1;
  }

  static double Pct(List<double> v, double p) {
    if (v.Count == 0) return -1;
    var s = new List<double>(v); s.Sort();
    return s[Math.Min(s.Count - 1, (int)Math.Ceiling(p * s.Count) - 1)];
  }

  void Run() {
    try {
      Guid clsid = new Guid(args[0]), profile = new Guid(args[1]);
      Invoke((Action)(() => {
        var mgr = (ITfInputProcessorProfileMgr)Activator.CreateInstance(
            Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
        Guid keyboard = new Guid("34745C63-B2F0-4784-8B67-5E12C8701A31");
        for (int attempt = 0; ; attempt++) {
          int hr = mgr.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 | 0x4 | 0x1);
          if (hr != 0) throw new Exception("ActivateProfile 0x" + hr.ToString("x"));
          TfInputProcessorProfile active;
          if (mgr.GetActiveProfile(ref keyboard, out active) == 0 && active.clsid == clsid &&
              active.guidProfile == profile) break;
          if (attempt >= 4) throw new Exception("指定の IME が有効にならない(有効なのは " + active.clsid + ")");
          Thread.Sleep(500);
        }
      }));
      Thread.Sleep(1500);
      using (var w = new StreamWriter(args[3], false, new UTF8Encoding(false))) {
        w.WriteLine("id\tgap\tpause\tidle\tkeys\tkey_p50\tkey_p95\tkey_max\tspace_ms\tsettled_ms\treading\tshown");
        foreach (string line in File.ReadAllLines(args[2], Encoding.UTF8)) {
          string[] f = line.Split('\t');
          if (f.Length < 5 || f[0].StartsWith("#")) continue;
          int gap = int.Parse(f[2]), pause = int.Parse(f[3]), idle = int.Parse(f[4]);
          Invoke((Action)(() => { other.Focus(); }));
          Thread.Sleep(150);
          Invoke((Action)(() => {
            box.Clear();
            Native.SetForegroundWindow(Handle);
            box.Focus();
            IntPtr c = Native.ImmGetContext(box.Handle);
            Native.ImmSetOpenStatus(c, true);
            Native.ImmSetConversionStatus(c, 0x1 | 0x8, 0x8);
            Native.ImmReleaseContext(box.Handle, c);
          }));
          Thread.Sleep(Math.Max(150, idle));
          EnsureForeground();
          var keys = new List<double>();
          // 打鍵ごとに、変換中の文字が変わるまでの時間(窓のスレッドが通知を受けた時刻まで)。
          foreach (char ch in f[1]) {
            short r = Native.VkKeyScanW(ch);
            if (r == -1) continue;
            string prev = Volatile.Read(ref box.Comp);
            int c0 = Volatile.Read(ref box.Count);
            long t0 = Stopwatch.GetTimestamp();
            Press((ushort)(r & 0xff), (r & 0x100) != 0);
            double ms = WaitComp(prev, c0, t0, 3000);
            if (ms >= 0) keys.Add(ms);
            int rest = gap - (int)Math.Max(0, ms);
            if (rest > 0) Thread.Sleep(rest);
          }
          if (pause > 0) Thread.Sleep(pause);
          EnsureForeground();
          string before = Volatile.Read(ref box.Comp);
          int s0 = Volatile.Read(ref box.Count);
          long ts = Stopwatch.GetTimestamp();
          Press(0x20);
          // Space から、変換中の文字が読みから変わるまで(変換の結果が欄に出た時刻)。
          double space = WaitComp(before, s0, ts, 8000);
          string shown = Volatile.Read(ref box.Comp);
          // その後も AI の答えで差し替わることがある。1 秒変わらなくなるまで見て、最後に変わった時刻を残す。
          double settled = space;
          if (space >= 0) {
            long quietFrom = Stopwatch.GetTimestamp();
            int seen = Volatile.Read(ref box.Count);
            while ((Stopwatch.GetTimestamp() - quietFrom) * 1000.0 / Stopwatch.Frequency < 1000) {
              if (Volatile.Read(ref box.Count) != seen) {
                seen = Volatile.Read(ref box.Count);
                string now = Volatile.Read(ref box.Comp);
                if (now != shown && now.Length > 0) {
                  shown = now;
                  settled = (Volatile.Read(ref box.At) - ts) * 1000.0 / Stopwatch.Frequency;
                }
                quietFrom = Stopwatch.GetTimestamp();
              }
              Thread.Sleep(1);
            }
          }
          w.WriteLine(string.Join("\t", new string[] {
              f[0], gap.ToString(), pause.ToString(), idle.ToString(), keys.Count.ToString(),
              Pct(keys, 0.5).ToString("F1"), Pct(keys, 0.95).ToString("F1"), (keys.Count > 0 ? keys.Max() : -1).ToString("F1"),
              space.ToString("F1"), settled.ToString("F1"), before, shown }));
          w.Flush();
          EnsureForeground();
          Press(0x1B); Thread.Sleep(80); Press(0x1B); Thread.Sleep(80); Press(0x1B);
          Thread.Sleep(200);
        }
      }
    } catch (Exception e) {
      File.WriteAllText(args[3] + ".error.txt", e.ToString());
    }
    Invoke((Action)Close);
  }

  [STAThread]
  static void Main(string[] a) {
    Application.EnableVisualStyles();
    Application.Run(new Probe(a));
  }
}
