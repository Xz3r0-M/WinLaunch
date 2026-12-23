using Microsoft.Win32;
using System;
using System.IO;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace WinLaunch
{
    /// <summary>
    /// Interaktionslogik für RenameItem.xaml
    /// </summary>
    partial class EditItem : Window
    {
        #region Properties

        private SBItem ActiveItem;
        private MainWindow ClientWindow;

        #endregion Properties

        #region item properties backup

        private BitmapSource IconBackup;
        private string ApplicationPathBackup;
        private string NameBackup;
        private string KeywordsBackup;
        private string IconPathBackup;
        private string ArgumentsBackup;
        private bool RunAsAdminBackup;
        private bool ShowMiniaturesBackup;

        private void PerformBackup(SBItem Item)
        {
            IconBackup = Item.Icon;
            ApplicationPathBackup = Item.ApplicationPath;
            NameBackup = Item.Name;
            KeywordsBackup = Item.Keywords;
            IconPathBackup = Item.IconPath;
            ArgumentsBackup = Item.Arguments;
            RunAsAdminBackup = Item.RunAsAdmin;
            ShowMiniaturesBackup = Item.ShowMiniatures;
        }

        private void RestoreBackup(SBItem Item)
        {
            Item.Icon = IconBackup;
            Item.ApplicationPath = ApplicationPathBackup;
            Item.Name = NameBackup;
            Item.Keywords = KeywordsBackup;
            Item.IconPath = IconPathBackup;
            Item.Arguments = ArgumentsBackup;
            Item.RunAsAdmin = RunAsAdminBackup;
            Item.ShowMiniatures = ShowMiniaturesBackup;

            Item.UpdateIcon();
        }

        #endregion item properties backup

        private void PositionWindowAtItem(SBItem item, MainWindow host)
        {
            Point itemCenter = item.GetPosition();
            itemCenter.X += item.GetOffset().X + item.ContentRef.ActualWidth / 2.0;
            itemCenter.Y += item.ContentRef.ActualHeight / 2.0;

            double scale = host.CanvasScale.ScaleX;
            itemCenter.X = host.Left + itemCenter.X * scale;
            itemCenter.Y = host.Top + itemCenter.Y * scale;

            int screenIndex = MiscUtils.GetScreenIndexFromPoint(
                new System.Drawing.Point((int)itemCenter.X, (int)itemCenter.Y));
            if (screenIndex < 0 || screenIndex >= System.Windows.Forms.Screen.AllScreens.Length)
            {
                MiscUtils.CenterInScreen(this, MiscUtils.GetActiveScreenIndex());
                return;
            }

            System.Drawing.Rectangle bounds = System.Windows.Forms.Screen.AllScreens[screenIndex].Bounds;
            double dpi = MiscUtils.GetDPIScale();
            double screenLeft = bounds.Left / dpi;
            double screenTop = bounds.Top / dpi;
            double screenRight = bounds.Right / dpi;
            double screenBottom = bounds.Bottom / dpi;

            Left = Math.Max(screenLeft, Math.Min(itemCenter.X - Width / 2.0, screenRight - Width));
            Top = Math.Max(screenTop, Math.Min(itemCenter.Y - Height / 2.0, screenBottom - Height));
        }

        public EditItem(MainWindow MainWindow, SBItem Item)
        {
            InitializeComponent();
            this.KeyDown += new KeyEventHandler(EditItem_KeyDown);
            this.Loaded += new RoutedEventHandler(EditItem_Loaded);

            if (Item.IsFolder)
            {
                PathGrid.IsEnabled = false;
                ArgumentsGrid.IsEnabled = false;
                this.cbAdmin.IsEnabled = false;
                this.cbAdmin.Visibility = Visibility.Collapsed;
                this.cbShowMiniatures.Visibility = Visibility.Visible;
                this.gdKeywords.Visibility = Visibility.Collapsed;
            }
            else
            {
                this.cbShowMiniatures.Visibility = Visibility.Collapsed;
            }

            this.NameBox.Text = Item.Name;
            this.KeywordsBox.Text = Item.Keywords;

            string filepath = Item.ApplicationPath;

            if (filepath.EndsWith(".lnk"))
            {
                if (ItemCollection.IsInCache(filepath))
                {
                    filepath = Path.Combine(AppPaths.LinkCachePath, filepath);
                    filepath = Path.GetFullPath(filepath);
                }

                //get actual path if its a link
                filepath = MiscUtils.GetShortcutTargetFile(filepath);

                if (string.IsNullOrEmpty(filepath))
                {
                    filepath = Item.ApplicationPath;
                }
            }

            this.PathBox.Text = filepath;
            this.ArgumentsBox.Text = Item.Arguments;
            this.cbAdmin.IsChecked = Item.RunAsAdmin;
            this.cbShowMiniatures.IsChecked = Item.ShowMiniatures;

            this.ActiveItem = Item;
            this.ClientWindow = MainWindow;

            //Set Icon Preview
            IconFrame.Source = this.ActiveItem.Icon;

            //backup settings
            PerformBackup(Item);
        }

        private void EditItem_Loaded(object sender, RoutedEventArgs e)
        {
            PositionWindowAtItem(this.ActiveItem, this.ClientWindow);
        }

        private void EditItem_KeyDown(object sender, KeyEventArgs e)
        {
            if (e.Key == Key.Escape)
            {
                RestoreBackup(this.ActiveItem);
                this.Close();
            }
        }

        private void cbShowMiniatures_Checked(object sender, RoutedEventArgs e)
        {
            if (this.ActiveItem != null)
            {
                this.ActiveItem.ShowMiniatures = (bool)cbShowMiniatures.IsChecked;
                this.ActiveItem.UpdateFolderIcon();
            }
        }

        private void ConfirmClicked(object sender, RoutedEventArgs e)
        {
            this.ActiveItem.Name = NameBox.Text;

            if (this.ActiveItem.IsFolder)
            {
                this.ActiveItem.ShowMiniatures = (bool)cbShowMiniatures.IsChecked;
            }
            else
            {
                this.ActiveItem.Keywords = KeywordsBox.Text;

                this.ActiveItem.ApplicationPath = PathBox.Text;
                this.ActiveItem.Arguments = ArgumentsBox.Text;
                this.ActiveItem.RunAsAdmin = (bool)cbAdmin.IsChecked;
            }


            this.ActiveItem.UpdateIcon();

            if (this.ActiveItem.IsFolder)
            {
                this.ActiveItem.UpdateFolderIcon();
            }

            this.DialogResult = true;
            this.Close();
        }

        private void CancelClicked(object sender, RoutedEventArgs e)
        {
            RestoreBackup(this.ActiveItem);

            this.DialogResult = false;
            this.Close();
        }

        private void ResetIconButton_Click(object sender, RoutedEventArgs e)
        {
            //restore icon path
            this.ActiveItem.IconPath = null;

            if (this.ActiveItem.IsFolder)
            {
                this.ActiveItem.Icon = SBItem.FolderIcon;

                if (this.ActiveItem.IsFolder)
                {
                    this.ActiveItem.UpdateFolderIcon();
                }
            }
            else
            {
                string path = this.ActiveItem.ApplicationPath;

                if (Path.GetExtension(path).ToLower() == ".lnk" && ItemCollection.IsInCache(path))
                {
                    path = Path.Combine(AppPaths.LinkCachePath, path);
                }

                this.ActiveItem.Icon = SBItem.LoadingImage;

                try
                {
                    this.ActiveItem.Icon = MiscUtils.GetFileThumbnail(path);
                }
                catch { }
            }

            IconFrame.Source = this.ActiveItem.Icon;
        }

        private void IconFrame_MouseDown(object sender, MouseButtonEventArgs e)
        {
            try
            {
                //Load new Icon
                OpenFileDialog op = new OpenFileDialog();
                op.Title = TranslationSource.Instance["SelectIcon"];
                op.Filter = "Image files (*.png)|*.png|Image files (*.jpg)|*.jpg|All Files (*.*)|*.*";
                if (op.ShowDialog() == true)
                {
                    this.ActiveItem.Icon = SBItem.LoadingImage;

                    //try to load the replacement icon
                    try
                    {
                        this.ActiveItem.Icon = MiscUtils.LoadBitmapImage(op.FileName, 128);

                        //save icon to cache
                        string extension = Path.GetExtension(op.FileName);
                        string guid = Guid.NewGuid().ToString();

                        string iconPath = guid + extension;

                        //Set as IconPath
                        this.ActiveItem.IconPath = iconPath;

                        if(!Directory.Exists(AppPaths.IconCachePath))
                            Directory.CreateDirectory(AppPaths.IconCachePath);

                        MiscUtils.SaveBitmapImage(this.ActiveItem.Icon, Path.Combine(AppPaths.IconCachePath, iconPath));
                    }
                    catch { }

                    IconFrame.Source = this.ActiveItem.Icon;

                    if (this.ActiveItem.IsFolder)
                    {
                        this.ActiveItem.UpdateFolderIcon();
                    }
                }
            }
            catch (Exception ex)
            {
                ModernDialog.Show(ex.Message + " " + ex.InnerException.Message);
            }
        }

        private void ChoosePathButton_Click(object sender, RoutedEventArgs e)
        {
            ChoosePathContextMenu.PlacementTarget = ChoosePathButton;
            ChoosePathContextMenu.IsOpen = true;
        }

        private void FileMenuItem_Click(object sender, RoutedEventArgs e)
        {
            OpenFileDialog op = new OpenFileDialog();
            if (op.ShowDialog() == true)
            {
                this.ActiveItem.ApplicationPath = op.FileName;
                this.PathBox.Text = this.ActiveItem.ApplicationPath;

                //only load icon if no replacement icon is set
                if (this.ActiveItem.IconPath == null)
                {
                    this.ActiveItem.Icon = SBItem.LoadingImage;

                    try
                    {
                        this.ActiveItem.Icon = MiscUtils.GetFileThumbnail(this.ActiveItem.ApplicationPath);
                    }
                    catch { }

                    IconFrame.Source = this.ActiveItem.Icon;
                }
            }
        }

        private void FolderMenuItem_Click(object sender, RoutedEventArgs e)
        {
            System.Windows.Forms.FolderBrowserDialog ofd = new System.Windows.Forms.FolderBrowserDialog();
            System.Windows.Forms.DialogResult result = ofd.ShowDialog();

            if (result == System.Windows.Forms.DialogResult.OK)
            {
                this.ActiveItem.ApplicationPath = ofd.SelectedPath;
                this.PathBox.Text = this.ActiveItem.ApplicationPath;

                //only load icon if no replacement icon is set
                if (this.ActiveItem.IconPath == null)
                {
                    this.ActiveItem.Icon = SBItem.LoadingImage;

                    try
                    {
                        this.ActiveItem.Icon = MiscUtils.GetFileThumbnail(this.ActiveItem.ApplicationPath);
                    }
                    catch { }

                    IconFrame.Source = this.ActiveItem.Icon;
                }
            }
        }


    }
}