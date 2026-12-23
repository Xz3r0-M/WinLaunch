using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace WinLaunch
{
    public partial class ModernDialog : Window
    {
        private ModernDialog()
        {
            InitializeComponent();
        }

        public static MessageBoxResult Show(string message)
        {
            return Show(null, message, "WinLaunch", MessageBoxButton.OK, MessageBoxImage.None);
        }

        public static MessageBoxResult Show(string message, string title)
        {
            return Show(null, message, title, MessageBoxButton.OK, MessageBoxImage.None);
        }

        public static MessageBoxResult Show(string message, string title, MessageBoxButton buttons)
        {
            return Show(null, message, title, buttons, MessageBoxImage.None);
        }

        public static MessageBoxResult Show(string message, string title, MessageBoxButton buttons, MessageBoxImage image)
        {
            return Show(null, message, title, buttons, image);
        }

        public static MessageBoxResult Show(Window owner, string message, string title,
            MessageBoxButton buttons = MessageBoxButton.OK, MessageBoxImage image = MessageBoxImage.None,
            MessageBoxResult defaultResult = MessageBoxResult.None)
        {
            var dialog = new ModernDialog
            {
                Owner = owner ?? Application.Current?.MainWindow,
                Title = title
            };
            dialog.MessageText.Text = message ?? string.Empty;
            dialog.ConfigureIcon(image);
            dialog.ConfigureButtons(buttons, defaultResult);
            dialog.ShowDialog();
            return dialog.DialogResultToMessageBoxResult;
        }

        private MessageBoxResult DialogResultToMessageBoxResult { get; set; } = MessageBoxResult.None;

        private void ConfigureIcon(MessageBoxImage image)
        {
            switch (image)
            {
                case MessageBoxImage.Error:
                    DialogIcon.Background = new SolidColorBrush(Color.FromRgb(255, 235, 238));
                    DialogIconText.Foreground = new SolidColorBrush(Color.FromRgb(220, 38, 38));
                    DialogIconText.Text = "!";
                    break;
                case MessageBoxImage.Warning:
                    DialogIcon.Background = new SolidColorBrush(Color.FromRgb(255, 247, 220));
                    DialogIconText.Foreground = new SolidColorBrush(Color.FromRgb(180, 110, 0));
                    DialogIconText.Text = "!";
                    break;
                case MessageBoxImage.Question:
                    DialogIcon.Background = new SolidColorBrush(Color.FromRgb(232, 242, 255));
                    DialogIconText.Foreground = new SolidColorBrush(Color.FromRgb(0, 122, 255));
                    DialogIconText.Text = "?";
                    break;
                default:
                    DialogIcon.Visibility = Visibility.Collapsed;
                    break;
            }
        }

        private void ConfigureButtons(MessageBoxButton buttons, MessageBoxResult defaultResult)
        {
            switch (buttons)
            {
                case MessageBoxButton.YesNo:
                    AddButton("否", MessageBoxResult.No, false);
                    AddButton("是", MessageBoxResult.Yes, true);
                    break;
                case MessageBoxButton.OKCancel:
                    AddButton("取消", MessageBoxResult.Cancel, false);
                    AddButton("确定", MessageBoxResult.OK, true);
                    break;
                case MessageBoxButton.YesNoCancel:
                    AddButton("取消", MessageBoxResult.Cancel, false);
                    AddButton("否", MessageBoxResult.No, false);
                    AddButton("是", MessageBoxResult.Yes, true);
                    break;
                default:
                    AddButton("确定", MessageBoxResult.OK, true);
                    break;
            }
        }

        private void AddButton(string text, MessageBoxResult result, bool primary)
        {
            var button = new Button
            {
                Content = text,
                MinWidth = 86,
                Margin = new Thickness(8, 0, 0, 0),
                IsDefault = primary,
                IsCancel = result == MessageBoxResult.Cancel
            };
            button.Click += (sender, args) =>
            {
                DialogResultToMessageBoxResult = result;
                DialogResult = result == MessageBoxResult.Yes || result == MessageBoxResult.OK;
                Close();
            };
            ButtonsPanel.Children.Add(button);
        }

        protected override void OnClosed(System.EventArgs e)
        {
            if (DialogResultToMessageBoxResult == MessageBoxResult.None)
                DialogResultToMessageBoxResult = MessageBoxResult.Cancel;
            base.OnClosed(e);
        }
    }
}
