using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;
using System.Collections.ObjectModel;

namespace WinLaunch
{
    public partial class InstantSettings : Window
    {
        public MainWindow mainWindow { get; set; }

        public Settings settings { get; set; }
        public Theme theme { get; set; }
        public ObservableCollection<string> IconTextFonts { get; } = new ObservableCollection<string>();
        public ObservableCollection<double> IconTextSizes { get; } = new ObservableCollection<double> { 10, 11, 12, 13, 14, 15, 16, 18, 20 };

        DelayedAction UpdateBackgroundBlurAction = new DelayedAction();

        public InstantSettings(MainWindow mainWindow)
        {
            settings = Settings.CurrentSettings;
            theme = Theme.CurrentTheme;
            this.mainWindow = mainWindow;

            DataContext = this;

            InitializeComponent();
            LoadIconTextFontChoices();
            cbIconTextFontFamily.SelectedValue = settings.IconTextFontFamily;
            cbIconTextFontSize.SelectedValue = settings.IconTextFontSize;

            // Keep slider ranges consistent with the panel's 75% limit.
            LeftDrawerWidthSlider.Maximum = RightDrawerWidthSlider.Maximum = Math.Max(140, mainWindow.ActualWidth * 0.75);
            TopDrawerHeightSlider.Maximum = Math.Max(140, mainWindow.ActualHeight * 0.75);
            Loaded += InstantSettings_Loaded;
            Closing += InstantSettings_Closing;
        }

        internal void SelectDrawer(DrawerSide side)
        {
            Categories.SelectedItem = LayoutTab;
            DrawerSides.SelectedIndex = side == DrawerSide.Left ? 0 : side == DrawerSide.Top ? 1 : 2;
            // The shortcut is called before ShowDialog, when the scroll extent is still zero.
            Loaded += (sender, args) => LayoutScroll.ScrollToVerticalOffset(
                DrawerHeading.TranslatePoint(new Point(), LayoutScroll).Y + LayoutScroll.VerticalOffset);
        }

        void InstantSettings_Loaded(object sender, RoutedEventArgs e)
        {
            InitSettings();

            //attach events
            //general
            cbFillScreen.Checked += UpdateWindow;
            cbFillScreen.Unchecked += UpdateWindow;

            cbDeskMode.Checked += CbDeskMode_Checked;
            cbDeskMode.Unchecked += CbDeskMode_Checked;

            //multi screen
            cbScreens.SelectionChanged += cbScreens_SelectionChanged;

            //Icons
            slIconSize.ValueChanged += UpdateIconSize;
            slIconShadowOpacity.ValueChanged += UpdateIconShadows;

            cbShowItemIconText.Checked += CbShowIconText_CheckedChange;
            cbShowItemIconText.Unchecked += CbShowIconText_CheckedChange;

            cbShowFolderIconText.Checked += CbShowIconText_CheckedChange;
            cbShowFolderIconText.Unchecked += CbShowIconText_CheckedChange;

            cpIconTextColor.SelectedColorChanged += UpdateIconColors;
            cpIconTextShadowColor.SelectedColorChanged += UpdateIconColors;

            //columns & rows
            slColumnsSlider.ValueChanged += UpdateItems;
            slRowsSlider.ValueChanged += UpdateItems;
            slFolderColumnsSlider.ValueChanged += UpdateFolders;

            //Background
            cbEnableAero.Checked += UpdateBackground;
            cbEnableAero.Unchecked += UpdateBackground;

            cbEnableAcrylic.Checked += UpdateBackground;
            cbEnableAcrylic.Unchecked += UpdateBackground;

            slBackgroundTint.ValueChanged += UpdateBackgroundTint;
            slBlurRadius.ValueChanged += UpdateBackgroundBlur;

            cbEnableCustomBackground.Checked += UpdateCustomBackground;
            cbEnableCustomBackground.Unchecked += UpdateBackground;

            cbSortAlphabetically.Checked += CbSortAlphabetically_Checked;
            cbSortAlphabetically.Unchecked += CbSortAlphabetically_Unchecked;
            cbSortFoldersFirst.Checked += CbSortFoldersFirst_Checked;
            cbSortFoldersFirst.Unchecked += CbSortFoldersFirst_Unchecked;
            cbSortFolderContentsOnly.Checked += CbSortFolderContentsOnly_Checked;
        }

        private void tbTranslationLink_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            this.Close();
            mainWindow.StartFlyOutAnimation();

            MiscUtils.OpenURL("http://winlaunch.org/translate.php");
        }

        private void InitDeskMode()
        {
            cbDeskMode.IsChecked = settings.DeskMode;
        }

        private void CbDeskMode_Checked(object sender, RoutedEventArgs e)
        {
            settings.DeskMode = (bool)cbDeskMode.IsChecked;
        }

        private void cbTrayIcon_Changed(object sender, RoutedEventArgs e)
        {
            if (mainWindow == null || settings == null) return;
            mainWindow.SetTrayIconEnabled(settings.TrayIconEnabled);
        }

        void InstantSettings_Closing(object sender, System.ComponentModel.CancelEventArgs e)
        {
            ApplySettings();

            //save settings
            Settings.SaveSettings(Settings.CurrentSettings);
            Theme.SaveTheme(Theme.CurrentTheme);
        }

        void InitSettings()
        {
            InitLocalization();
            InitSortAlphabetically();
            InitAutostart();
            InitScreenSelection();
            InitHotkey();
            InitDeskMode();
            InitAero();
            InitPatrons();

            tbVersion.Text = Assembly.GetExecutingAssembly().GetName().Version.ToString();
        }




        private void ApplySettings()
        {
            ApplyAutostart();
            ApplyColumnsSetting();
            ApplyDeskMode();
            UpdateCheck.RunThreaded();
        }

        private void ApplyDeskMode()
        {
            if (settings.DeskMode)
            {
                mainWindow.MakeDesktopChildWindow();
            }
            else
            {
                mainWindow.UnsetDesktopChild();
            }
        }

        #region General
        /// <summary>
        /// </summary>
        /// <param name="sender"></param>
        /// <param name="e"></param>

        void InitAutostart()
        {
            try
            {
                cbAutostart.IsChecked = Autostart.IsAutoStartEnabled("WinLaunch", Assembly.GetExecutingAssembly().Location, " -hide");
            }
            catch
            {
                //cant access registry -> disable option
                cbAutostart.IsEnabled = false;
            }
        }

        void ApplyAutostart()
        {
            if ((bool)cbAutostart.IsChecked)
            {
                Autostart.SetAutoStart("WinLaunch", Assembly.GetExecutingAssembly().Location, " -hide");
            }
            else
            {
                if (Autostart.IsAutoStartEnabled("WinLaunch", Assembly.GetExecutingAssembly().Location, " -hide"))
                    Autostart.UnsetAutoStart("WinLaunch");
            }
        }

        void UpdateWindow(object sender, RoutedEventArgs e)
        {
            mainWindow.UpdateWindowPosition();
        }
        #endregion

        #region Items
        private void btnClearItems_Click(object sender, RoutedEventArgs e)
        {
            if (ModernDialog.Show(TranslationSource.Instance["CantBeUndoneWarning"], TranslationSource.Instance["Warning"], MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
            {
                mainWindow.ClearAllItems();
            }
        }

        void InitSortAlphabetically()
        {
            cbSortAlphabetically.IsChecked = Settings.CurrentSettings.SortItemsAlphabetically;
        }

        private void CbSortAlphabetically_Checked(object sender, RoutedEventArgs e)
        {
            if (ModernDialog.Show(TranslationSource.Instance["CantBeUndoneWarning"], TranslationSource.Instance["Warning"], MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
            {
                mainWindow.SortItemsAlphabetically();

                Settings.CurrentSettings.SortItemsAlphabetically = (bool)cbSortAlphabetically.IsChecked;
            }
            else
            {
                cbSortAlphabetically.IsChecked = false;
            }
        }

        private void CbSortAlphabetically_Unchecked(object sender, RoutedEventArgs e)
        {
            Settings.CurrentSettings.SortItemsAlphabetically = (bool)cbSortAlphabetically.IsChecked;
        }

        private void CbSortFoldersFirst_Unchecked(object sender, RoutedEventArgs e)
        {
            mainWindow.SortItemsAlphabetically();
        }

        private void CbSortFoldersFirst_Checked(object sender, RoutedEventArgs e)
        {
            mainWindow.SortItemsAlphabetically();
        }

        private void CbSortFolderContentsOnly_Checked(object sender, RoutedEventArgs e)
        {
            if (ModernDialog.Show(TranslationSource.Instance["CantBeUndoneWarning"], TranslationSource.Instance["Warning"], MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
            {
                mainWindow.SortItemsAlphabetically();
            }
            else
            {
                cbSortFolderContentsOnly.IsChecked = false;
            }
        }

        #endregion

        #region Localization
        List<CultureInfo> cultures = TranslationSource.GetAvailableCultures().ToList();

        public void InitLocalization()
        {
            foreach (CultureInfo culture in cultures)
            {
                cbbLanguages.Items.Add(culture.DisplayName);
            }

            //select current culture
            cbbLanguages.SelectedIndex = cultures.IndexOf(TranslationSource.Instance.CurrentCulture);
        }

        private void cbbLanguages_SelectionChanged(object sender, SelectionChangedEventArgs e)
        {
            //update language settings
            settings.SelectedLanguage = cultures[cbbLanguages.SelectedIndex].Name;
            TranslationSource.Instance.CurrentCulture = cultures[cbbLanguages.SelectedIndex];

            //refresh combobox
            int selectedIndex = cbbMiddleMouseActivation.SelectedIndex;
            cbbMiddleMouseActivation.SelectedIndex = -1;
            cbbMiddleMouseActivation.SelectedIndex = selectedIndex;
            cbbMiddleMouseActivation.Items.Refresh();
        }
        #endregion

        #region Multi monitors
        void InitScreenSelection()
        {
            System.Windows.Forms.Screen[] Screens = System.Windows.Forms.Screen.AllScreens;
            int ScreenCount = Screens.GetUpperBound(0) + 1;
            int ScreenIndex = settings.ScreenIndex;

            if (ScreenIndex > ScreenCount - 1)
                ScreenIndex = ScreenCount - 1;

            cbScreens.Items.Clear();

            //add items to the combobox
            for (int i = 0; i < ScreenCount; i++)
            {
                ComboBoxItem Entry = new ComboBoxItem();
                Entry.Content = TranslationSource.Instance["Screen"] + " " + (i + 1).ToString();

                cbScreens.Items.Add(Entry);
            }

            if (!settings.OpenOnActiveDesktop)
                cbScreens.SelectedIndex = ScreenIndex;
        }

        private void cbScreens_SelectionChanged(object sender, SelectionChangedEventArgs e)
        {
            if (cbScreens.SelectedIndex != -1)
            {
                //update screen
                settings.ScreenIndex = cbScreens.SelectedIndex;

                mainWindow.UpdateWindowPosition();
            }
        }
        #endregion

        #region Hotkey
        bool waitingForHotkey = false;

        private void InitHotkey()
        {
            btnHotKey.Content = settings.HotKeyExtend;
        }

        private void btnHotKey_Click(object sender, RoutedEventArgs e)
        {
            if (!waitingForHotkey)
            {
                //listen for hotkey event 
                btnHotKey.Content = TranslationSource.Instance["PressAKey"];
                waitingForHotkey = true;
            }
        }

        private void btnHotKey_KeyDown(object sender, KeyEventArgs e)
        {
            if (waitingForHotkey && e.Key != Key.LWin && e.Key != Key.RWin &&
                e.Key != Key.System &&
                e.Key != Key.LeftShift && e.Key != Key.RightShift &&
                e.Key != Key.LeftCtrl && e.Key != Key.RightCtrl)
            {
                e.Handled = true;

                waitingForHotkey = false;
                btnHotKey.Content = e.Key;
                settings.HotKeyExtend = e.Key;
            }
        }
        #endregion

        #region Columns & rows
        private void UpdateItems(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            if (settings.SortItemsAlphabetically)
            {
                mainWindow.SortItemsAlphabetically();
            }
        }

        void UpdateFolders(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            mainWindow.SBM.UpdateFolderPosition();
        }

        void ApplyColumnsSetting()
        {
            settings.Columns = (int)slColumnsSlider.Value;
            settings.Rows = (int)slRowsSlider.Value;
            settings.FolderColumns = (int)slFolderColumnsSlider.Value;
        }
        #endregion

        #region Themes
        private void tblThemes_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            this.Close();
            mainWindow.StartFlyOutAnimation();

            MiscUtils.OpenURL("https://winlaunch.org/themes.php");
        }
        #endregion

        #region Icons
        private void UpdateIconSize(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            //update ui
            mainWindow.SBM.UpdateIcons();
        }

        private void UpdateIconShadows(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            //update ui
            mainWindow.SBM.UpdateIcons();
        }

        private void UpdateIconColors(object sender, RoutedPropertyChangedEventArgs<Color> e)
        {
            //update ui
            mainWindow.SBM.UpdateIcons();
        }

        private void CbShowIconText_CheckedChange(object sender, RoutedEventArgs e)
        {
            mainWindow.SBM.UpdateIcons();
        }

        private void LoadIconTextFontChoices()
        {
            IconTextFonts.Clear();
            foreach (FontFamily family in Fonts.SystemFontFamilies
                .OrderBy(f => f.Source, StringComparer.CurrentCultureIgnoreCase))
                IconTextFonts.Add(family.Source);

            if (string.IsNullOrWhiteSpace(settings.IconTextFontFamily) ||
                !IconTextFonts.Contains(settings.IconTextFontFamily, StringComparer.CurrentCultureIgnoreCase))
            {
                settings.IconTextFontFamily = IconTextFonts.Contains("Segoe UI") ? "Segoe UI" : IconTextFonts.FirstOrDefault();
            }

            if (!IconTextSizes.Contains(settings.IconTextFontSize))
                settings.IconTextFontSize = 14.0;
        }

        private void IconTextFontFamily_SelectionChanged(object sender, SelectionChangedEventArgs e)
        {
            if (settings != null)
                mainWindow.SBM.UpdateIcons();
        }

        private void IconTextFontSize_SelectionChanged(object sender, SelectionChangedEventArgs e)
        {
            if (settings != null)
                mainWindow.SBM.UpdateIcons();
        }
        #endregion

        #region Background
        void InitAero()
        {
            spAero.IsEnabled = GlassUtils.IsBlurBehindAvailable();

            if (!spAero.IsEnabled)
            {
                theme.UseAeroBlur = false;
            }

            cbEnableAcrylic.IsEnabled = theme.UseAeroBlur;
            slBackgroundTint.IsEnabled = theme.UseAeroBlur;
            spBackgroundImageOptions.IsEnabled = !theme.UseAeroBlur;
        }

        void UpdateBackground(object sender, RoutedEventArgs e)
        {
            if (theme.UseAeroBlur && !mainWindow.AllowsTransparency)
            {
                //we need to restart to switch
                if (ModernDialog.Show(TranslationSource.Instance["AeroSwitch"], TranslationSource.Instance["EnableAero"], MessageBoxButton.OKCancel, MessageBoxImage.Exclamation) == MessageBoxResult.OK)
                {
                    //save theme and restart 
                    Theme.SaveTheme(Theme.CurrentTheme);

                    //restart
                    MiscUtils.RestartApplication();
                }
                else
                {
                    //clicked no
                    theme.UseAeroBlur = false;
                    BindingOperations.GetBindingExpression(cbEnableAero, CheckBox.IsCheckedProperty).UpdateTarget();
                }
            }
            else
            {
                cbEnableAcrylic.IsEnabled = theme.UseAeroBlur;
                slBackgroundTint.IsEnabled = theme.UseAeroBlur;
                spBackgroundImageOptions.IsEnabled = !theme.UseAeroBlur;

                mainWindow.SetupThemes();
            }
        }

        void UpdateBackgroundTint(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            mainWindow.UpdateBackgroundColors();
        }

        void UpdateBackgroundBlur(object sender, RoutedPropertyChangedEventArgs<double> e)
        {
            UpdateBackgroundBlurAction.RunIn(400, () =>
            {
                UpdateBackgroundBlur();
            });
        }

        void UpdateBackgroundBlur()
        {
            slBlurRadius.IsEnabled = false;

            //force reblur
            theme.BlurredBackground = null;

            mainWindow.ForceBackgroundUpdate(() =>
            {
                slBlurRadius.IsEnabled = true;
            });
        }

        private void UpdateCustomBackground(object sender, RoutedEventArgs e)
        {
            try
            {
                //load new background image
                OpenFileDialog ofd = new OpenFileDialog();
                ofd.Multiselect = false;
                ofd.Filter = "Images (*.png,*.jpg,*.jpeg)|*.png;*.jpg;*.jpeg";

                if ((bool)ofd.ShowDialog())
                {
                    //add files 
                    theme.Background = MiscUtils.LoadBitmapImage(ofd.FileName);

                    //save it to theme folder
                    theme.SaveBackground();

                    //update background
                    mainWindow.SetupThemes();

                    return;
                }
            }
            catch (Exception ex)
            {
                ModernDialog.Show(ex.Message);
            }

            theme.UseCustomBackground = false;
            BindingOperations.GetBindingExpression(cbEnableCustomBackground, CheckBox.IsCheckedProperty).UpdateTarget();
        }

        #endregion

        #region About
        private void tbEmailLink_MouseDown(object sender, MouseButtonEventArgs e)
        {
            tbEmailLink.Text = "winlaunch.official@gmail.com (" + TranslationSource.Instance["Copied"] + ")";

            Clipboard.SetText("winlaunch.official@gmail.com");
        }

        private async void btnCheckUpdate_Click(object sender, RoutedEventArgs e)
        {
            await UpdateCheck.CheckAsync(this, true);
        }
        private void btnDiscord_Click(object sender, RoutedEventArgs e)
        {
            this.Close();
            mainWindow.StartFlyOutAnimation();

            MiscUtils.OpenURL("https://bit.ly/winlaunchDiscord");
        }

        #endregion

        #region Patreon
        private void InitPatrons()
        {
            tblPatrons.Text = "Nano Nutrino\r\nJarrod K.\r\nSam K.\r\nFreddy G.\r\nTowiWakka\r\nKen C.\r\nEdvard E.\r\nMega Unix\r\nThomas H.\r\n";
        }

        private void runPatreon_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            this.Close();
            mainWindow.StartFlyOutAnimation();

            MiscUtils.OpenURL("https://bit.ly/winlaunchpatreon");
        }
        #endregion

        #region Backup and Restore
        private void btnSaveBackup_Click(object sender, RoutedEventArgs e)
        {
            SaveFileDialog sfd = new SaveFileDialog
            {
                Filter = "WinLaunch Backup|*.WLbackup",
                FileName = "WinLaunch." + DateTime.Now.ToString("MM.dd.yyyy"),
                OverwritePrompt = true
            };

            if ((bool)sfd.ShowDialog())
            {
                try
                {
                    Settings.SaveSettings(settings);
                    ConfigurationBackup.Create(sfd.FileName);
                    ModernDialog.Show(TranslationSource.Instance["BackupCreateSuccess"] + " " + sfd.FileName, TranslationSource.Instance["Success"], MessageBoxButton.OK, MessageBoxImage.Information);
                }
                catch (Exception ex)
                {
                    ModernDialog.Show(TranslationSource.Instance["BackupCreateError"] + ex.Message, TranslationSource.Instance["Error"], MessageBoxButton.OK, MessageBoxImage.Error);
                }
            }
        }

        private void btnLoadBackup_Click(object sender, RoutedEventArgs e)
        {
            OpenFileDialog ofd = new OpenFileDialog { Filter = "WinLaunch Backup|*.WLbackup" };
            if ((bool)ofd.ShowDialog() && ModernDialog.Show(TranslationSource.Instance["BackupRestoreInfo"], TranslationSource.Instance["BackupRestore"], MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
            {
                try
                {
                    ConfigurationBackup.Restore(ofd.FileName);
                    MiscUtils.RestartApplication();
                }
                catch (Exception ex)
                {
                    ModernDialog.Show(TranslationSource.Instance["BackupRestoreError"] + " " + ex.Message, TranslationSource.Instance["Error"], MessageBoxButton.OK, MessageBoxImage.Error);
                }
            }
        }
        #endregion
    }
}
