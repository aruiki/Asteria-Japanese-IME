// 画面の出し分けとボタン。
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Navigation;
using WixToolset.BootstrapperApplicationApi;

namespace Asteria.Setup
{
    public partial class SetupWindow : Window
    {
        private readonly AsteriaBA _ba;
        private readonly SetupModel _m;
        private bool _confirming;  // 「中止しますか?」を出している
        private bool _canceling;   // 中止を頼んだ。戻し終えるまで待つ

        public SetupWindow(AsteriaBA ba) : this(ba, ba.Model, SetupTheme.WindowsIsLight(), SystemParameters.HighContrast) { }

        // プレビュー(Preview.cs)は ba なしで作る。
        internal SetupWindow(AsteriaBA ba, SetupModel model, bool light, bool highContrast)
        {
            _ba = ba;
            _m = model;
            InitializeComponent();
            SetupTheme.Apply(Resources, light, highContrast);
            _m.PropertyChanged += OnModelChanged;
            Refresh();
        }

        private void OnModelChanged(object sender, PropertyChangedEventArgs e)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.Invoke(() => OnModelChanged(sender, e));
                return;
            }
            Refresh();
        }

        internal void Refresh()
        {
            bool running = _m.Page == SetupPage.Progress;
            if (!running) _confirming = false;  // 確かめている間に終わったら、結果を出す

            VersionText.Text = $"日本語入力 {_m.Version}".TrimEnd();
            StatusText.Text = _canceling ? "中止中" : _m.Status;
            UpdateRemaining();
            SuccessTitle.Text = _m.SuccessTitle;
            SetText(SuccessText, _m.SuccessText);
            ErrorTitle.Text = _m.ErrorTitle;
            SetText(ErrorText, _m.ErrorText);
            SetBar(_m.Percent);

            Show(LoadingPage, _m.Page == SetupPage.Loading);
            Show(InstallPage, _m.Page == SetupPage.Install);
            Show(ModifyPage, _m.Page == SetupPage.Modify);
            Show(ProgressPage, running && !_confirming);
            Show(ConfirmPage, running && _confirming);
            Show(SuccessPage, _m.Page == SetupPage.Success);
            Show(FailurePage, _m.Page == SetupPage.Failure);
            CloseButton.Visibility = running ? Visibility.Hidden : Visibility.Visible;
            CancelButton.IsEnabled = !_canceling;
        }

        // 文が空なら、行ごと詰める。
        private static void SetText(TextBlock block, string text)
        {
            block.Text = text;
            block.Visibility = string.IsNullOrEmpty(text) ? Visibility.Collapsed : Visibility.Visible;
        }

        // 残り時間は、受け取り始めてからの経過時間と受け取った割合から見積もる(1 秒ごとに書き直す)。
        private DateTime? _progressStart;
        private readonly System.Windows.Threading.DispatcherTimer _clock =
            new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        internal TimeSpan? PreviewElapsed;  // プレビュー用

        private void UpdateRemaining()
        {
            bool running = _m.Page == SetupPage.Progress && !_canceling;
            if (!running || _m.DownloadPercent < 0 || _m.DownloadPercent >= 100)
            {
                _clock.Stop();
                _progressStart = null;
                // 入れている間は、Windows がファイルを確かめ終えるまで、進み具合が動かないことがある(#509)。
                RemainingText.Text = running && _m.DownloadPercent >= 100 ? "残り数分" : "";
                return;
            }
            if (_progressStart == null)
            {
                _progressStart = DateTime.UtcNow;
                _clock.Tick -= OnClock;
                _clock.Tick += OnClock;
                _clock.Start();
            }
            TimeSpan elapsed = PreviewElapsed ?? (DateTime.UtcNow - _progressStart.Value);
            RemainingText.Text = ProgressText.Remaining(elapsed, _m.DownloadPercent);
        }

        private void OnClock(object sender, EventArgs e) => UpdateRemaining();

        // Windows の設定で動きを切っている人には、動かさない。
        private static Duration Motion(int milliseconds) =>
            TimeSpan.FromMilliseconds(SystemParameters.ClientAreaAnimation ? milliseconds : 0);

        // 画面を切り替えるときは、ふわっと出す(0.18 秒)。
        private static void Show(UIElement page, bool visible)
        {
            if (visible == (page.Visibility == Visibility.Visible)) return;
            page.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            if (visible)
            {
                page.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, Motion(180)) { EasingFunction = new QuadraticEase() });
            }
        }

        private void SetBar(int percent) =>
            Bar.BeginAnimation(RangeBase.ValueProperty,
                new DoubleAnimation(Math.Max(0, Math.Min(100, percent)), Motion(250)) { EasingFunction = new QuadraticEase() });

        // いちばん押してほしいボタンは、指すと虹が少し流れる(設定画面のボタンと同じ)。
        private void OnGoEnter(object sender, MouseEventArgs e) => Flow((Button)sender, SetupTheme.GoHoverStart, SetupTheme.GoHoverEnd);
        private void OnGoLeave(object sender, MouseEventArgs e) => Flow((Button)sender, SetupTheme.GoStart, SetupTheme.GoEnd);

        private static void Flow(Button button, Point start, Point end)
        {
            if (!(button.Background is LinearGradientBrush brush)) return;  // ハイコントラスト
            if (brush.IsFrozen) button.Background = brush = brush.Clone();
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            brush.BeginAnimation(LinearGradientBrush.StartPointProperty, new PointAnimation(start, Motion(500)) { EasingFunction = ease });
            brush.BeginAnimation(LinearGradientBrush.EndPointProperty, new PointAnimation(end, Motion(500)) { EasingFunction = ease });
        }

        private void OnDrag(object sender, MouseButtonEventArgs e)
        {
            if (e.ButtonState == MouseButtonState.Pressed) DragMove();
        }

        private void OnInstall(object sender, RoutedEventArgs e) => _ba.Start(LaunchAction.Install);
        private void OnRepair(object sender, RoutedEventArgs e) => _ba.Start(LaunchAction.Repair);
        private void OnUninstall(object sender, RoutedEventArgs e) => _ba.Start(LaunchAction.Uninstall);

        private void OnCancel(object sender, RoutedEventArgs e)
        {
            Confirm(true);
            ContinueButton.Focus();
        }

        private void OnContinue(object sender, RoutedEventArgs e) => Confirm(false);

        private void OnConfirmCancel(object sender, RoutedEventArgs e)
        {
            _ba.Cancel();
            _canceling = true;
            Confirm(false);
        }

        internal void Confirm(bool confirming)
        {
            _confirming = confirming;
            Refresh();
        }

        private void OnClose(object sender, RoutedEventArgs e) => Close();

        private void OnLink(object sender, RequestNavigateEventArgs e)
        {
            Process.Start(new ProcessStartInfo(e.Uri.AbsoluteUri) { UseShellExecute = true });
            e.Handled = true;
        }
    }
}
