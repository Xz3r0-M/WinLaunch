using System;
using System.Drawing;
using System.IO;
using System.Windows;
using System.Windows.Forms;
using Application = System.Windows.Application;

namespace WinLaunch
{
    internal sealed class TrayIconService : IDisposable
    {
        private readonly MainWindow ownerWindow;
        private NotifyIcon notifyIcon;
        private ContextMenuStrip contextMenu;

        public TrayIconService(MainWindow ownerWindow)
        {
            this.ownerWindow = ownerWindow;
        }

        public bool IsEnabled => notifyIcon != null;

        public void SetEnabled(bool enabled)
        {
            if (enabled)
                Create();
            else
                DisposeIcon();
        }

        private void Create()
        {
            if (notifyIcon != null) return;

            contextMenu = new ContextMenuStrip();
            contextMenu.Items.Add("显示主界面", null, (sender, args) => ownerWindow.ShowFromTray());
            contextMenu.Items.Add("退出", null, async (sender, args) => await ownerWindow.QuitAsync());

            notifyIcon = new NotifyIcon
            {
                Icon = LoadIcon(),
                Visible = true,
                Text = "WinLaunch",
                ContextMenuStrip = contextMenu
            };
            notifyIcon.MouseClick += NotifyIcon_MouseClick;
        }

        private Icon LoadIcon()
        {
            // Use the same PE icon configured by <ApplicationIcon> in the project.
            // This is the icon Windows shows for WinLaunch.exe itself.
            string executablePath = System.Windows.Forms.Application.ExecutablePath;
            if (File.Exists(executablePath))
            {
                Icon executableIcon = Icon.ExtractAssociatedIcon(executablePath);
                if (executableIcon != null)
                    return new Icon(executableIcon, SystemInformation.SmallIconSize);
            }

            string path = Path.Combine(AppPaths.Root, "icon.ico");
            if (File.Exists(path))
                return new Icon(path);

            return SystemIcons.Application;
        }

        private void NotifyIcon_MouseClick(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                ownerWindow.ShowFromTray();
                return;
            }

            // ContextMenuStrip handles the native right-click menu.
        }

        private void DisposeIcon()
        {
            if (notifyIcon == null) return;
            notifyIcon.Visible = false;
            notifyIcon.MouseClick -= NotifyIcon_MouseClick;
            notifyIcon.Dispose();
            notifyIcon = null;
            contextMenu?.Dispose();
            contextMenu = null;
        }

        public void Dispose()
        {
            DisposeIcon();
        }
    }
}
