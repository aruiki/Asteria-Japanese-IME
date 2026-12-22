// アプリの表(mozc/tools/app_matrix.py)で使う、入力先の窓。ブラウザーやメモ帳のほかに、よくある作りの入力欄を並べる。
//   AppHosts.exe activate                     Asteria をこのセッションの入力方式にする
//   AppHosts.exe wpf|edit|richedit <目印>      入力欄が 1 つの窓。中身を窓の題「<目印>|<文字>」に出す(外から読むため)
//   AppHosts.exe console <目印> <出力.txt>     1 行ずつ読み、受け取った行を <出力.txt> に足す(コンソール用に作った exe で使う)
// 使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ使う。
using System;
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
    var box = new System.Windows.Controls.TextBox { FontSize = 24, AcceptsReturn = true };
    var window = new System.Windows.Window { Title = marker + "|", Width = 700, Height = 300, Left = 0, Top = 0, Content = box };
    box.TextChanged += (s, e) => window.Title = marker + "|" + box.Text;
    window.Loaded += (s, e) => { Activate(0x10000000); box.Focus(); };
    new System.Windows.Application().Run(window);
  }

  static void Forms(string marker, System.Windows.Forms.TextBoxBase box) {
    System.Windows.Forms.Application.EnableVisualStyles();
    var form = new System.Windows.Forms.Form { Text = marker + "|", Width = 700, Height = 300,
      StartPosition = System.Windows.Forms.FormStartPosition.Manual, Location = new System.Drawing.Point(0, 0) };
    box.Multiline = true; box.Dock = System.Windows.Forms.DockStyle.Fill;
    box.Font = new System.Drawing.Font("Yu Gothic UI", 18);
    form.Controls.Add(box);
    // RichEdit は Text を読むと未確定の文字が確定することがあるので、中身が変わった時だけ題に出す。
    box.TextChanged += (s, e) => form.Text = marker + "|" + box.Text;
    form.Shown += (s, e) => { Activate(0x10000000); box.Focus(); };
    System.Windows.Forms.Application.Run(form);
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
      case "console": Lines(a[1], a[2]); return 0;
      default: return 2;
    }
  }
}
