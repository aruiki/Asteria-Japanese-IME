// アプリの表(mozc/tools/app_matrix.py)で使う、入力先の窓。ブラウザーやメモ帳のほかに、よくある作りの入力欄を並べる。
//   AppHosts.exe activate                     Asteria をこのセッションの入力方式にする
//   AppHosts.exe wpf|edit|richedit <目印>      入力欄が 1 つの窓。中身を窓の題「<目印>|<文字>」に出す(外から読むため)。
//                                            F9 で、選んだ字の選び直しをアプリの側から頼む(Word や Excel と同じ向き)
//                                            wpf では、F8 でタブを入れ、F10 で字数の上限を決める
//   AppHosts.exe pair <目印>                  EDIT の上に、もう 1 つ EDIT がある窓。題に出るのは下の欄
//   AppHosts.exe old <目印>                   昔の作り(ANSI)のアプリの EDIT。場所を、字でなくバイトで数える
//   AppHosts.exe own <目印>                   自分で字を描くアプリ(サクラエディタや Excel など)の入力欄
//   AppHosts.exe console <目印> <出力.txt>     1 行ずつ読み、受け取った行を <出力.txt> に足す(コンソール用に作った exe で使う)
// 使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ使う。
using System;
using System.Reflection;
using System.Runtime.InteropServices;

[ComImport, Guid("71C6E74C-0F28-11D8-A82A-00065B84435C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IProfileMgr {
  [PreserveSig] int ActivateProfile(uint type, ushort langid, ref Guid clsid, ref Guid profile, IntPtr hkl, uint flags);
}

static class AppHosts {
  static readonly Guid Clsid = new Guid("2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591");
  static readonly Guid Profile = new Guid("455A87E7-275F-4582-92CB-6600917A436D");

  static int Activate(uint scope) {
    var mgr = (IProfileMgr)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
    Guid c = Clsid, p = Profile;
    // TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE
    return mgr.ActivateProfile(1, 0x0411, ref c, ref p, IntPtr.Zero, scope | 0x4 | 0x1);
  }

  static void Wpf(string marker) {
    var box = new System.Windows.Controls.TextBox { FontSize = 24, AcceptsReturn = true, TextWrapping = System.Windows.TextWrapping.Wrap };
    var window = new System.Windows.Window { Title = marker + "|", Width = 700, Height = 300, Left = 0, Top = 0, Content = box };
    box.TextChanged += (s, e) => window.Title = marker + "|" + box.Text;
    box.PreviewKeyDown += (s, e) => {
      if (e.Key == System.Windows.Input.Key.F9) { e.Handled = true; AskToReconvert(box); }
      if (e.Key == System.Windows.Input.Key.F8) { e.Handled = true; box.SelectedText = "\t"; box.Select(box.Text.Length, 0); }
      // 字数の上限を、いまの字数にする。もう 1 度押すと、上限をなくす。F10 は、Windows のキーとして届く。
      if (e.SystemKey == System.Windows.Input.Key.F10) { e.Handled = true; box.MaxLength = box.MaxLength > 0 ? 0 : box.Text.Length; }
    };
    window.Loaded += (s, e) => { Activate(0x10000000); box.Focus(); };
    new System.Windows.Application().Run(window);
  }

  /// 選んでいる字の選び直しを、新しい方式(TSF)で頼む。右クリックのメニューにある「再変換」と同じ。外に出ている呼び方はない。
  static void AskToReconvert(System.Windows.Controls.TextBox box) {
    const BindingFlags any = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
    object editor = typeof(System.Windows.Controls.Primitives.TextBoxBase).GetProperty("TextEditor", any).GetValue(box, null);
    object store = editor.GetType().GetProperty("TextStore", any).GetValue(editor, null);
    store.GetType().GetMethod("QueryRangeOrReconvertSelection", any).Invoke(store, new object[] { true });
  }

  [DllImport("imm32.dll")] static extern IntPtr ImmGetContext(IntPtr window);
  [DllImport("imm32.dll")] static extern bool ImmReleaseContext(IntPtr window, IntPtr context);
  [DllImport("imm32.dll", CharSet = CharSet.Unicode)]
  static extern bool ImmSetCompositionStringW(IntPtr context, uint index, byte[] data, uint size, byte[] reading, uint readingSize);

  /// 選び直す字の渡し方(RECONVERTSTRING)。text の全体と、その begin 字目から end 字目まで。長さは字数、場所はバイト数。
  static byte[] ToReconvert(string text, int begin, int end) {
    byte[] letters = System.Text.Encoding.Unicode.GetBytes(text);
    int length = end - begin, place = begin * 2;
    var data = new System.IO.MemoryStream();
    var writer = new System.IO.BinaryWriter(data);
    foreach (int n in new[] { 32 + letters.Length, 0, text.Length, 32, length, place, length, place }) writer.Write(n);
    writer.Write(letters);
    return data.ToArray();
  }

  /// 選び直しを、古い方式(IMM32)で頼む。選び直せるかを尋ねてから頼むのは、EDIT の右クリックの「再変換」やサクラエディタと同じ。
  static void AskToReconvert(IntPtr window, string text, int begin, int end) {
    byte[] data = ToReconvert(text, begin, end);
    IntPtr context = ImmGetContext(window);
    ImmSetCompositionStringW(context, 0x20000, data, (uint)data.Length, null, 0);  // SCS_QUERYRECONVERTSTRING
    ImmSetCompositionStringW(context, 0x10000, data, (uint)data.Length, null, 0);  // SCS_SETRECONVERTSTRING
    ImmReleaseContext(window, context);
  }

  /// 自分で字を描くアプリの入力欄。日本語入力に文章の中の場所を渡さず、決まった字を 1 字ずつ受け取る。選び直しは、
  ///   変換キー(F7 の後)  日本語入力に尋ねられて、選んだ字を渡す(サクラエディタなど)
  ///   変換キー(F8 の後)  尋ねられたら、字は渡さずに、その場で自分から頼む(Excel)
  ///   F9                 自分から頼む(メニューの「再変換」など)
  sealed class OwnBox : System.Windows.Forms.Control {
    [DllImport("user32.dll")] static extern bool CreateCaret(IntPtr window, IntPtr bitmap, int width, int height);
    [DllImport("user32.dll")] static extern bool SetCaretPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowCaret(IntPtr window);
    [DllImport("user32.dll")] static extern bool DestroyCaret();
    [DllImport("imm32.dll")] static extern bool ImmNotifyIME(IntPtr context, uint action, uint index, uint value);
    [DllImport("imm32.dll")] static extern bool ImmSetCompositionWindow(IntPtr context, int[] form);
    [DllImport("imm32.dll", CharSet = CharSet.Unicode)] static extern bool ImmSetCompositionFontW(IntPtr context, [In] LogFont font);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    sealed class LogFont {
      public int height, width, escapement, orientation, weight;
      public byte italic, underline, strikeOut, charSet, outPrecision, clipPrecision, quality, pitchAndFamily;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string face;
    }
    int begin, end;  // 選んでいる所
    bool likeExcel;

    public OwnBox() {
      SetStyle(System.Windows.Forms.ControlStyles.Selectable | System.Windows.Forms.ControlStyles.UserPaint |
               System.Windows.Forms.ControlStyles.AllPaintingInWmPaint | System.Windows.Forms.ControlStyles.OptimizedDoubleBuffer, true);
      BackColor = System.Drawing.Color.White;
    }

    void Put(string letters) {
      string text = Text;
      int place = begin + letters.Length;
      text = text.Substring(0, begin) + letters + text.Substring(end);
      begin = end = place;
      Text = text;
      Invalidate();
    }

    System.Drawing.Point PlaceOf(int letter) {
      string[] rows = Text.Substring(0, letter).Split('\n');
      string row = rows[rows.Length - 1];
      int width = row == "" ? 0 : System.Windows.Forms.TextRenderer.MeasureText(row, Font).Width;
      return new System.Drawing.Point(width, (rows.Length - 1) * Font.Height);
    }

    protected override void OnGotFocus(EventArgs e) {
      base.OnGotFocus(e);
      CreateCaret(Handle, IntPtr.Zero, 2, Font.Height);
      ShowCaret(Handle);
      Invalidate();
    }
    protected override void OnLostFocus(EventArgs e) { DestroyCaret(); base.OnLostFocus(e); }

    protected override bool IsInputKey(System.Windows.Forms.Keys key) { return true; }
    protected override bool IsInputChar(char letter) { return true; }

    protected override void OnPaint(System.Windows.Forms.PaintEventArgs e) {
      e.Graphics.DrawString(Text, Font, begin == end ? System.Drawing.Brushes.Black : System.Drawing.Brushes.Blue, ClientRectangle);
      System.Drawing.Point place = PlaceOf(end);
      if (Focused) SetCaretPos(place.X, place.Y);
    }

    protected override void WndProc(ref System.Windows.Forms.Message m) {
      int what = (int)(long)m.WParam;
      switch (m.Msg) {
        case 0x102:  // WM_CHAR
        case 0x286:  // WM_IME_CHAR
          if (what == 8) { if (begin == end && begin > 0) --begin; Put(""); }
          if (what == 13) Put("\n");
          if (what >= 32) Put(((char)what).ToString());
          return;
        case 0x100:  // WM_KEYDOWN
          if (what == 0x2E) { if (begin == end && end < Text.Length) ++end; Put(""); }  // Delete
          if (what == 0x41 && ModifierKeys == System.Windows.Forms.Keys.Control) { begin = 0; end = Text.Length; Invalidate(); }
          if (what == 0x23) { begin = end = Text.Length; Invalidate(); }  // End
          if (what == 0x76 || what == 0x77) likeExcel = what == 0x77;  // F7・F8
          if (what == 0x78) AskToReconvert(Handle, Text, begin, end);  // F9
          break;
        case 0x201:  // WM_LBUTTONDOWN
          // 変換中の字があれば、カーソルを動かす前に、決めてもらう。頼まなければ、変換は開いたまま残る。
          IntPtr typing = ImmGetContext(Handle);
          ImmNotifyIME(typing, 0x15, 1, 0);  // NI_COMPOSITIONSTR、CPS_COMPLETE
          ImmReleaseContext(Handle, typing);
          Focus(); begin = end = Text.Length; Invalidate();
          break;
        case 0x10D:  // WM_IME_STARTCOMPOSITION。変換中の字を、選んでいる所の頭から出してもらう。
          IntPtr context = ImmGetContext(Handle);
          System.Drawing.Point place = PlaceOf(begin);
          var font = new LogFont();
          Font.ToLogFont(font);
          ImmSetCompositionFontW(context, font);
          ImmSetCompositionWindow(context, new[] { 2, place.X, place.Y, 0, 0, 0, 0 });  // CFS_POINT
          ImmReleaseContext(Handle, context);
          break;
        case 0x288:  // WM_IME_REQUEST の IMR_RECONVERTSTRING
          if (what != 4 || begin == end) break;
          if (likeExcel) { AskToReconvert(Handle, Text, begin, end); return; }
          byte[] data = ToReconvert(Text, begin, end);
          if (m.LParam != IntPtr.Zero) Marshal.Copy(data, 0, m.LParam, data.Length);
          m.Result = (IntPtr)data.Length;
          return;
      }
      base.WndProc(ref m);
    }
  }

  [StructLayout(LayoutKind.Sequential, Pack = 4)] struct HowToGet { public int bytes, flags, codepage; public IntPtr letter, used; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, uint message, ref HowToGet how, System.Text.StringBuilder text);

  // RichTextBox.Text は、段落の中の改行(\v)も段落の終わりと同じ \n で返す。見分けるため、中の字をそのまま尋ねる。
  static string TextOf(System.Windows.Forms.Control box) {
    var rich = box as System.Windows.Forms.RichTextBox;
    if (rich == null) return box.Text;
    var text = new System.Text.StringBuilder(rich.TextLength + 16);
    var how = new HowToGet { bytes = text.Capacity * 2, flags = 4, codepage = 1200 };  // GT_RAWTEXT、UTF-16
    SendMessageW(rich.Handle, 0x45E, ref how, text);  // EM_GETTEXTEX
    return text.ToString().Replace('\r', '\n');
  }

  static void Forms(string marker, System.Windows.Forms.Control box, System.Windows.Forms.TextBox above = null) {
    System.Windows.Forms.Application.EnableVisualStyles();
    var form = new System.Windows.Forms.Form { Text = marker + "|", Width = 700, Height = 300,
      StartPosition = System.Windows.Forms.FormStartPosition.Manual, Location = new System.Drawing.Point(0, 0) };
    var lines = box as System.Windows.Forms.TextBoxBase;
    if (lines != null) lines.Multiline = true;
    box.Dock = System.Windows.Forms.DockStyle.Fill;
    box.Font = new System.Drawing.Font("Yu Gothic UI", 18);
    form.Controls.Add(box);
    if (above != null) {
      above.Multiline = true; above.Dock = System.Windows.Forms.DockStyle.Top; above.Height = 60; above.Font = box.Font;
      form.Controls.Add(above);
    }
    // RichEdit は Text を読むと未確定の文字が確定することがあるので、中身が変わった時だけ題に出す。
    box.TextChanged += (s, e) => form.Text = marker + "|" + TextOf(box);
    box.KeyDown += (s, e) => {
      if (e.KeyCode == System.Windows.Forms.Keys.F9 && lines != null) AskToReconvert(box.Handle, lines.SelectedText, 0, lines.SelectedText.Length);
    };
    form.Shown += (s, e) => { Activate(0x10000000); box.Focus(); };
    System.Windows.Forms.Application.Run(form);
  }

  sealed class OldForm : System.Windows.Forms.Form {
    [DllImport("user32.dll", CharSet = CharSet.Ansi)]
    static extern IntPtr CreateWindowExA(uint ex, string type, string name, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr id, IntPtr module, IntPtr param);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr w, System.Text.StringBuilder l);
    [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr window);
    [DllImport("user32.dll")] static extern bool MoveWindow(IntPtr window, int x, int y, int w, int h, bool draw);
    [DllImport("user32.dll")] static extern bool IsWindowUnicode(IntPtr window);
    readonly string marker;
    readonly System.Drawing.Font font = new System.Drawing.Font("Yu Gothic UI", 18);
    IntPtr box;

    public OldForm(string marker) {
      this.marker = marker;
      Text = marker + "|"; Width = 700; Height = 300; Location = new System.Drawing.Point(0, 0);
      StartPosition = System.Windows.Forms.FormStartPosition.Manual;
    }

    protected override void OnLoad(EventArgs e) {
      base.OnLoad(e);
      // WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
      box = CreateWindowExA(0, "EDIT", "", 0x50001044, 0, 0, ClientSize.Width, ClientSize.Height, Handle, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      if (IsWindowUnicode(box)) throw new InvalidOperationException("昔の作りの EDIT にならない");
      SendMessageW(box, 0x30, font.ToHfont(), (IntPtr)1);  // WM_SETFONT
    }
    protected override void OnShown(EventArgs e) { base.OnShown(e); AppHosts.Activate(0x10000000); SetFocus(box); }
    protected override void OnActivated(EventArgs e) { base.OnActivated(e); SetFocus(box); }
    protected override void OnResize(EventArgs e) { base.OnResize(e); if (box != IntPtr.Zero) MoveWindow(box, 0, 0, ClientSize.Width, ClientSize.Height, true); }
    protected override bool ProcessDialogKey(System.Windows.Forms.Keys key) { return false; }
    protected override void WndProc(ref System.Windows.Forms.Message m) {
      base.WndProc(ref m);
      if (m.Msg != 0x111 || ((long)m.WParam >> 16 & 0xffff) != 0x300) return;  // WM_COMMAND, EN_CHANGE
      int length = (int)SendMessageW(box, 0x0E, IntPtr.Zero, IntPtr.Zero);
      var text = new System.Text.StringBuilder(length + 1);
      SendMessageW(box, 0x0D, (IntPtr)(length + 1), text);
      Text = marker + "|" + text;
    }
  }

  static void Lines(string marker, string path) {
    Console.InputEncoding = System.Text.Encoding.Unicode;
    Console.Title = marker;
    string line;
    while ((line = Console.ReadLine()) != null)
      System.IO.File.AppendAllText(path, line + "\n", new System.Text.UTF8Encoding(false));
  }

  [STAThread] static int Main(string[] a) {
    // app_matrix.py が、使い捨ての Windows だと確かめてから付ける。
    if (Environment.GetEnvironmentVariable("ASTERIA_DISPOSABLE_WINDOWS") != "1") return 2;
    switch (a[0]) {
      case "activate": return Activate(0x20000000);  // TF_IPPMF_FORSESSION
      case "wpf": Wpf(a[1]); return 0;
      case "edit": Forms(a[1], new System.Windows.Forms.TextBox()); return 0;
      case "richedit": Forms(a[1], new System.Windows.Forms.RichTextBox()); return 0;
      case "pair": Forms(a[1], new System.Windows.Forms.TextBox(), new System.Windows.Forms.TextBox()); return 0;
      case "old": System.Windows.Forms.Application.Run(new OldForm(a[1])); return 0;
      case "own": Forms(a[1], new OwnBox()); return 0;
      case "console": Lines(a[1], a[2]); return 0;
      default: return 2;
    }
  }
}
