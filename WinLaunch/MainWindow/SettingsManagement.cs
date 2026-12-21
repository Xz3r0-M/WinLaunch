using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Interop;

namespace WinLaunch
{
    partial class MainWindow : Window
    {
        private void LoadSettings()
        {
            //Check for updates
            UpdateCheck.RunThreaded();

            //show the welcome dialog if version is new
            if (Assembly.GetExecutingAssembly().GetName().Version > Settings.CurrentSettings.version)
            {
                if (Settings.CurrentSettings.version == new Version("0.0.0.0"))
                {
                    FirstLaunch = true;
                }

                Settings.CurrentSettings.version = Assembly.GetExecutingAssembly().GetName().Version;
                Settings.SaveSettings(Settings.CurrentSettings);

                if(!StartHidden)
                {
                    Welcome welcome = new Welcome();
                    welcome.ShowDialog();
                }
            }
        }

        private void InitSettings()
        {
            //Init Controls

            #region Controls

            //when tablet mode is enabled instant move is off
            SBM.SetInstantMoveMode(!Settings.CurrentSettings.TabletMode);

            #endregion Controls

            //Init Activators
            try
            {
                InitHotCornerActivator();
                InitShortcutActivator();
                UpdateHotKeySettings();
                InitMiddleMouseButtonActivator();
                InitWindowsKeyActivation();
                InitDoubleKeytapActivation();

                UpdateGridSettings();

                UpdateMiddleMouseButtonActivator();

                UpdateDesktopWatcher();

                //update bindings
                settings = Settings.CurrentSettings;
                PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs("settings"));
            }
            catch
            {
                MessageBox.Show("Could not initialize some activation methods", "Winlaunch Error");
            }
        }

        private void UpdateDesktopWatcher()
        {
            //init desktop watcher
            if (Settings.CurrentSettings.WatchForDesktopLinks)
            {
                StartDesktopWatcher();
            }
            else
            {
                StopDesktopWatcher();
            }
        }

        private void UpdateGridSettings()
        {
            SBM.GM.XItems = Settings.CurrentSettings.Columns;
            SBM.GM.YItems = Settings.CurrentSettings.Rows;

            SBM.FolderGrid.XItems = Settings.CurrentSettings.FolderColumns;
            SBM.FolderGrid.YItems = Settings.CurrentSettings.FolderRows;
        }

        private void ApplySettings()
        {
            //when tablet mode is enabled instant move is off
            SBM.SetInstantMoveMode(!Settings.CurrentSettings.TabletMode);

            //update settings
            UpdateHotKeySettings();
            UpdateHotCornerSettings();
            UpdateMiddleMouseButtonActivator();
            UpdateWindowsKeyActivation();
            UpdateDoubleKeytapActivation();

            UpdateGridSettings();

            UpdateDesktopWatcher();

            //update bindings
            settings = Settings.CurrentSettings;
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs("settings"));
        }

        private void UpdateMiddleMouseButtonActivator()
        {
            if (Settings.CurrentSettings.MiddleMouseActivation == MiddleMouseButtonAction.Nothing)
                middleMouseActivator.Stop();
            else
                middleMouseActivator.Begin();
        }

        private void UpdateHotCornerSettings()
        {
            HotCorner.Corners corners = HotCorner.Corners.None;
            corners |= Settings.CurrentSettings.HotTopLeft ? HotCorner.Corners.TopLeft : HotCorner.Corners.None;
            corners |= Settings.CurrentSettings.HotTopRight ? HotCorner.Corners.TopRight : HotCorner.Corners.None;
            corners |= Settings.CurrentSettings.HotBottomRight ? HotCorner.Corners.BottomRight : HotCorner.Corners.None;
            corners |= Settings.CurrentSettings.HotBottomLeft ? HotCorner.Corners.BottomLeft : HotCorner.Corners.None;

            hotCorner.SetCorners(corners);
            hotCorner.SetDelay(Settings.CurrentSettings.HotCornerDelay);

            if (corners == HotCorner.Corners.None)
                Settings.CurrentSettings.HotCornersEnabled = false;

            if (!Settings.CurrentSettings.HotCornersEnabled)
                hotCorner.Active = false;
            else
                hotCorner.Active = true;
        }

        private void UpdateHotKeySettings()
        {
            var config = Settings.CurrentSettings;
            var source = PresentationSource.FromVisual(this) as HwndSource;
            var modifiers = (config.HotAlt ? HotKey.ModifierKeys.Alt : 0)
                | (config.HotControl ? HotKey.ModifierKeys.Control : 0)
                | (config.HotShift ? HotKey.ModifierKeys.Shift : 0)
                | (config.HotWin ? HotKey.ModifierKeys.Win : 0);
            if (config.HotKeyEnabled && hotkey != null && hotkey.Matches(source, config.HotKeyExtend, modifiers))
                return;

            hotkey?.Dispose();
            hotkey = null;
            if (!config.HotKeyEnabled || source == null) return;
            try
            {
                hotkey = new HotKey(source, config.HotKeyExtend, modifiers);
                hotkey.HotKeyPressed += HotKeyDown;
            }
            catch (System.ComponentModel.Win32Exception ex)
            {
                MessageBox.Show(this, ex.Message, TranslationSource.Instance["HotKeyActivation"],
                    MessageBoxButton.OK, MessageBoxImage.Warning);
            }
        }

        private void UpdateWindowsKeyActivation()
        {
            if (Settings.CurrentSettings.WindowsKeyActivationEnabled && !Settings.CurrentSettings.DeskMode)
            {
                wka.StartListening();
            }
            else
            {
                wka.StopListening();
            }
        }

        private void UpdateDoubleKeytapActivation()
        {
            if(Settings.CurrentSettings.DoubleTapCtrlActivationEnabled || 
                Settings.CurrentSettings.DoubleTapAltActivationEnabled)
            {
                if (Settings.CurrentSettings.DoubleTapCtrlActivationEnabled)
                    dka.CtrlActivated = true;
                else
                    dka.CtrlActivated = false;

                if (Settings.CurrentSettings.DoubleTapAltActivationEnabled)
                    dka.AltActivated = true;
                else
                    dka.AltActivated = false;

                dka.StartListening();
            }
            else
            {
                dka.StopListening();
            }
        }

        private void OpenSettingsDialog()
        {
            //disable hotkey
            ActivatorsEnabled = false;

            //stop move mode
            SBM.StopMoveMode();
            SBM.LockItems = true;
            SBM.HoldItem = null;

            try
            {
                var side = openDrawer?.Side;
                DrawerAddTarget = null;
                CloseAllDrawersInstant();
                var dialog = new InstantSettings(this) { Owner = this };
                if (side.HasValue) dialog.SelectDrawer(side.Value);
                dialog.ShowDialog();
                ApplySettings();
                ApplyDrawerSettings();
            }
            finally
            {
                SBM.LockItems = false;
                ActivatorsEnabled = true;
            }
        }
    }
}