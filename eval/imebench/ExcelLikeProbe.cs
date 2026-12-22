// Excel の「データの入力規則」で IME を切り替えるセルをまねた窓で、入力モードの共有の動きを確かめる(#373)。
// セルを選ぶたびに、そのセルの決まりで ImmSetOpenStatus を呼ぶ。文字を打つとセルの上に入力欄を出して
// (editor=child)、または表の窓のまま(editor=none)打ち、Enter で確定して右のセルへ移る。
// 使い方: ExcelLikeProbe.exe <clsid> <profile> <child|none> <out.txt>
using System;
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

[ComImport, Guid("AA80E801-2021-11D2-93E0-0060B067B86E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfThreadMgr {
  void Activate(out uint id);
  void Deactivate();
  void CreateDocumentMgr(out IntPtr d);
  void EnumDocumentMgrs(out IntPtr e);
  void GetFocus(out IntPtr d);
  void SetFocus(IntPtr d);
  void AssociateFocus(IntPtr h, IntPtr n, out IntPtr p);
  void IsThreadFocus(out int f);
  void GetFunctionProvider(ref Guid g, out IntPtr p);
  void EnumFunctionProviders(out IntPtr e);
  void GetGlobalCompartment(out ITfCompartmentMgr m);
}

[ComImport, Guid("7DCF57AC-18AD-438B-824D-979BFFB74B7C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfCompartmentMgr {
  void GetCompartment(ref Guid g, out ITfCompartment c);
}

[ComImport, Guid("BB08F7A9-607A-4384-8623-056892B64371"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfCompartment {
  void SetValue(uint id, ref object v);
  void GetValue(out object v);
}

static class N {
  [StructLayout(LayoutKind.Sequential)]
  public struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)]
  public struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)]
  public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public MOUSEINPUT mi; [FieldOffset(8)] public KEYBDINPUT ki; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("imm32.dll")] public static extern IntPtr ImmGetContext(IntPtr h);
  [DllImport("imm32.dll")] public static extern bool ImmReleaseContext(IntPtr h, IntPtr c);
  [DllImport("imm32.dll")] public static extern bool ImmSetOpenStatus(IntPtr c, bool o);
  [DllImport("imm32.dll")] public static extern bool ImmGetOpenStatus(IntPtr c);
  [DllImport("imm32.dll")] public static extern bool ImmGetConversionStatus(IntPtr c, out uint conv, out uint sent);
  [DllImport("imm32.dll")] public static extern bool ImmSetConversionStatus(IntPtr c, uint conv, uint sent);
  [DllImport("user32.dll")] public static extern IntPtr GetFocus();
  [DllImport("user32.dll")] public static extern short GetKeyState(int k);
  // TIP が「切り替えキーが押されている」と見るキーのうち、押されている(と見える)もの。
  public static string DownToggleKeys() {
    var sb = new StringBuilder();
    foreach (int k in new[] { 0x19, 0xF3, 0xF4, 0x16, 0x1A, 0x12, 0xC0 })
      if ((GetKeyState(k) & 0x8000) != 0) sb.Append(k.ToString("X2") + " ");
    sb.Append("| 19=" + ((ushort)GetKeyState(0x19)).ToString("X4") + " F3=" + ((ushort)GetKeyState(0xF3)).ToString("X4") + " F4=" + ((ushort)GetKeyState(0xF4)).ToString("X4"));
    return sb.ToString().Trim();
  }
  public static void ScanKey(ushort scan) {
    var a = new INPUT[2];
    a[0].type = 1; a[0].ki.scan = scan; a[0].ki.flags = 8; a[1].type = 1; a[1].ki.scan = scan; a[1].ki.flags = 8 | 2;
    SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
  }
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint type);
  // 半角/全角キー。英語配列では同じ場所が「`」なので、IME の切り替えのキー(VK_KANJI)を直接送る。
  public static void ToggleKey() { if (MapVirtualKeyW(0x29, 1) == 0xC0) Key(0x19); else ScanKey(0x29); }
  public static void Key(ushort vk) {
    var a = new INPUT[2];
    a[0].type = 1; a[0].ki.vk = vk; a[1].type = 1; a[1].ki.vk = vk; a[1].ki.flags = 2;
    SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
  }
}

// セルの決まり: 0 = オフ(英語モード), 1 = オン, 2 = ひらがな, -1 = コントロールなし
class Grid : Control {
  public static int[] Rules = { 0, 1, 0, 2, 0, 1 };
  public int Cell = 1;
  public TextBox Editor;
  public bool UseChild;
  public StringBuilder Log;
  public string[] Values = new string[6];
  public Grid() { SetStyle(ControlStyles.Selectable, true); TabStop = true; }
  protected override bool IsInputKey(Keys k) { return true; }
  public void ApplyRule(IntPtr hwnd) {
    int rule = Rules[Cell];
    if (rule < 0) return;
    IntPtr c = N.ImmGetContext(hwnd);
    if (rule == 0) { N.ImmSetOpenStatus(c, false); }
    else {
      N.ImmSetOpenStatus(c, true);
      if (rule == 2) N.ImmSetConversionStatus(c, 0x9, 0);
    }
    N.ImmReleaseContext(hwnd, c);
  }
  public void Select(int i) {
    Cell = Math.Max(0, Math.Min(Rules.Length - 1, i));
    ApplyRule(Handle);
    Invalidate();
  }
  void Commit() {
    if (Editor != null) {
      Values[Cell] = Editor.Text;
      var e = Editor; Editor = null;
      Focus();
      Controls.Remove(e); e.Dispose();
    }
    Select(Cell + 1);
  }
  protected override void OnKeyDown(KeyEventArgs e) {
    if (e.KeyCode == Keys.Right) Select(Cell + 1);
    else if (e.KeyCode == Keys.Left) Select(Cell - 1);
    else if (e.KeyCode == Keys.Return) Commit();
  }
  protected override void OnKeyPress(KeyPressEventArgs e) {
    if (char.IsControl(e.KeyChar)) return;
    if (UseChild) {
      Editor = new TextBox { Left = Cell * 100 + 2, Top = 2, Width = 96 };
      Editor.KeyDown += (s, ev) => { if (ev.KeyCode == Keys.Return) { ev.SuppressKeyPress = true; Commit(); } };
      Controls.Add(Editor);
      Editor.Focus();
      ApplyRule(Editor.Handle);
      Editor.Text = e.KeyChar.ToString();
      Editor.SelectionStart = 1;
    } else {
      Values[Cell] = (Values[Cell] ?? "") + e.KeyChar;
    }
    Invalidate();
  }
  protected override void OnPaint(PaintEventArgs e) {
    for (int i = 0; i < Rules.Length; i++) {
      var r = new Rectangle(i * 100, 0, 99, 30);
      if (i == Cell) e.Graphics.FillRectangle(Brushes.LightBlue, r);
      e.Graphics.DrawRectangle(Pens.Gray, r);
      e.Graphics.DrawString((Values[i] ?? "") + " [" + Rules[i] + "]", Font, Brushes.Black, r.X + 4, r.Y + 8);
    }
  }
}

static class P {
  static Guid clsid, profile;
  static Form form;
  static Grid grid;
  static ITfThreadMgr tm;
  static readonly Guid kShared = new Guid("9E988F7C-30C2-4B18-8D16-0D7EA1AFFB5F");
  static readonly Guid kDecision = new Guid("C3A1B7E2-5D4F-4A86-9B0E-2F6C8D1E7A35");

  static string Global(Guid g) {
    try {
      ITfCompartmentMgr m; tm.GetGlobalCompartment(out m);
      ITfCompartment c; m.GetCompartment(ref g, out c);
      object v; c.GetValue(out v);
      if (v == null) return "-";
      int x = Convert.ToInt32(v);
      return "0x" + x.ToString("x8");
    } catch (Exception e) { return "err:" + e.Message; }
  }
  static string Shared() {
    string s = Global(kShared);
    if (!s.StartsWith("0x")) return s;
    int x = Convert.ToInt32(s.Substring(2), 16);
    if ((x & 0x7f000000) != 0x2b000000) return s;
    return "open=" + (x & 1) + " conv=0x" + ((x >> 1) & 0xffff).ToString("x");
  }
  static string lastDecision = "";
  static string Decision() {
    string s = Global(kDecision);
    bool same = s == lastDecision; lastDecision = s;
    if (same) return "(no new change)";
    if (!s.StartsWith("0x")) return s;
    int x = Convert.ToInt32(s.Substring(2), 16);
    return "tip=" + (x & 1) + " key=" + ((x >> 1) & 1) + " focus=" + ((x >> 2) & 1) + " scope=" + ((x >> 3) & 1) +
           " pub=" + ((x >> 5) & 1) + " restore=" + ((x >> 6) & 1) + " user_ms=" + (((x >> 8) & 0xff) * 10) +
           " focus_ms=" + (((x >> 16) & 0xff) * 10);
  }
  static string State() {
    IntPtr h = N.GetFocus();
    IntPtr c = N.ImmGetContext(h);
    bool open = N.ImmGetOpenStatus(c);
    uint conv, sent; N.ImmGetConversionStatus(c, out conv, out sent);
    N.ImmReleaseContext(h, c);
    return "cell=" + grid.Cell + " rule=" + Grid.Rules[grid.Cell] + " open=" + (open ? 1 : 0) + " conv=0x" + conv.ToString("x") +
           " editor=" + (grid.Editor != null ? 1 : 0) + " | shared " + Shared() + " | last " + Decision() + " | down " + N.DownToggleKeys();
  }

  static void Step(StringBuilder r, string what, Action keys) {
    keys();
    Thread.Sleep(1200);
    string s = (string)form.Invoke(new Func<string>(State));
    r.AppendLine(what.PadRight(28) + s);
  }
  static void TypeText(string text) { foreach (char ch in text) { N.Key((ushort)char.ToUpper(ch)); Thread.Sleep(60); } }

  [STAThread] static void Main(string[] a) {
    clsid = new Guid(a[0]); profile = new Guid(a[1]);
    form = new Form { Text = "ExcelLikeProbe", Width = 640, Height = 120, StartPosition = FormStartPosition.Manual,
                      Location = new Point(200, 200), TopMost = true };
    if (a[2] == "plain") Grid.Rules = new[] { -1, -1, -1, -1, -1, -1 };
    grid = new Grid { Dock = DockStyle.Fill, UseChild = a[2] != "none" };
    form.Controls.Add(grid);
    var r = new StringBuilder();
    form.Shown += (s, e) => {
      var mgr = (ITfInputProcessorProfileMgr)Activator.CreateInstance(
          Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
      mgr.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 | 0x4 | 0x1);
      tm = (ITfThreadMgr)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("529A9E6B-6587-4F23-AB9E-9C7D683E3C50")));
      grid.Focus();
      grid.Select(1);
      new Thread(() => {
        Thread.Sleep(2500);
        form.Invoke(new Action(() => { N.SetForegroundWindow(form.Handle); grid.Focus(); }));
        Thread.Sleep(800);
        Step(r, "start B(on)", () => { });
        Step(r, "Left -> A(off)", () => N.Key(0x25));
        Step(r, "Right -> B(on)  no typing", () => N.Key(0x27));
        Step(r, "Left -> A(off)", () => N.Key(0x25));
        Step(r, "type abc in A", () => TypeText("abc"));
        Step(r, "Enter -> B(on)", () => N.Key(0x0D));
        Step(r, "Right -> C(off)", () => N.Key(0x27));
        Step(r, "Right -> D(hiragana)", () => N.Key(0x27));
        Step(r, "Left -> C(off)", () => N.Key(0x25));
        Step(r, "type xyz in C", () => TypeText("xyz"));
        Step(r, "Enter -> D(hiragana)", () => N.Key(0x0D));
        Step(r, "Right -> E(off)", () => N.Key(0x27));
        Step(r, "Right -> F(on)", () => N.Key(0x27));
        Step(r, "press hankaku/zenkaku", () => N.ToggleKey());
        Step(r, "press hankaku/zenkaku", () => N.ToggleKey());
        Step(r, "Left -> E(off)", () => N.Key(0x25));
        Step(r, "Right -> F(on)", () => N.Key(0x27));
        File.WriteAllText(a[3], r.ToString());
        form.Invoke(new Action(() => form.Close()));
      }) { IsBackground = true }.Start();
    };
    Application.Run(form);
  }
}
