// 開発用のプレビュー: 各画面を、明るい・暗い・ハイコントラスト(今の Windows の配色)で PNG に描く(インストールの仕組みは通らない)。
//   AsteriaSetupUI.exe --preview <出力フォルダー>
using System;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using WixToolset.BootstrapperApplicationApi;

namespace Asteria.Setup
{
    internal static class Preview
    {
        public static void Render(string dir)
        {
            Directory.CreateDirectory(dir);
            var shots = new (string name, Action<SetupModel> set)[]
            {
                ("1-install", m => m.Page = SetupPage.Install),
                ("2-download", m => { m.Status = "ダウンロード中"; m.DownloadPercent = 57; m.Page = SetupPage.Progress; }),
                ("2-progress", m => { m.Status = "コピー中"; m.DownloadPercent = 50; m.DownloadPercent = 100; m.ExecutePercent = 40; m.Page = SetupPage.Progress; }),
                ("3-confirm", m => { m.Status = "ダウンロード中"; m.DownloadPercent = 57; m.Page = SetupPage.Progress; }),
                ("4-success", m => m.Page = SetupPage.Success),
                ("4-success-restart", m => { m.RestartRequired = true; m.Page = SetupPage.Success; }),
                ("4-success-uninstall", m => { m.Action = LaunchAction.Uninstall; m.Page = SetupPage.Success; }),
                ("5-modify", m => m.Page = SetupPage.Modify),
                ("6-arm", m => { m.ErrorTitle = "この PC では使えません"; m.ErrorText = "64 ビット(x64)の Windows 10・11 用"; m.Page = SetupPage.Failure; }),
                ("6-canceled", m => { m.ErrorTitle = "インストールを中止"; m.Page = SetupPage.Failure; }),
                ("6-failure", m => { m.ErrorTitle = "インストール失敗"; m.ErrorText = "別のインストールが実行されています。このインストールを続行する前に、そのインストールを完了してください。"; m.Page = SetupPage.Failure; }),
            };
            foreach (string look in new[] { "light", "dark", "contrast" })
            foreach (var (name, set) in shots)
            {
                var model = new SetupModel { Version = "5.22.0" };
                set(model);
                var w = new SetupWindow(null, model, look == "light", look == "contrast")
                {
                    ShowActivated = false, Left = -10000, Top = -10000, PreviewElapsed = TimeSpan.FromSeconds(95),
                };
                w.Confirm(name == "3-confirm");  // 残り時間も、プレビューの経過時間で描き直す
                w.Show();
                w.UpdateLayout();
                // 切り替えのアニメーションを終えた状態で描く。
                foreach (UIElement page in new UIElement[] { w.InstallPage, w.ProgressPage, w.ConfirmPage, w.SuccessPage, w.ModifyPage, w.FailurePage, w.LoadingPage })
                {
                    page.BeginAnimation(UIElement.OpacityProperty, null);
                    page.Opacity = 1;
                }
                w.Bar.BeginAnimation(System.Windows.Controls.Primitives.RangeBase.ValueProperty, null);
                w.Bar.Value = model.Percent;
                w.UpdateLayout();
                double scale = 2.0;  // 200% の画面と同じ細かさで描く
                var bmp = new RenderTargetBitmap((int)(w.Width * scale), (int)(w.Height * scale),
                                                 96 * scale, 96 * scale, PixelFormats.Pbgra32);
                bmp.Render(w);
                var enc = new PngBitmapEncoder();
                enc.Frames.Add(BitmapFrame.Create(bmp));
                using (var f = File.Create(Path.Combine(dir, $"{name}-{look}.png"))) enc.Save(f);
                w.Close();
            }
        }
    }
}
