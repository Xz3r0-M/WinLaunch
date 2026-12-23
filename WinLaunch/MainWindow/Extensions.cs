using System;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace WinLaunch
{
    partial class MainWindow : Window
    {
        private void ExtensionsToggle_MouseDown(object sender, MouseButtonEventArgs e)
        {
            ToggleToolbar();
        }

        private void RunEditExtension(SBItem Item)
        {
            //disable hotkey
            ActivatorsEnabled = false;

            //activate extension
            EditItem EditItemDialog = new EditItem(this, Item);
            EditItemDialog.Owner = this;
            if ((bool)EditItemDialog.ShowDialog())
            {
                //rerender item
                if (Item.IsFolder)
                {
                    if (SBM.FolderOpen && SBM.ActiveFolder == Item)
                    {
                        //Update FolderTitle
                        if (Theme.CurrentTheme.UseVectorFolder)
                        {
                            FolderTitle.Text = Item.Name;
                        }
                        else
                        {
                            FolderTitleNew.Text = Item.Name;
                        }
                    }
                }

                TriggerSaveItemsDelayed();
            }

            //end extension
            SBM.ExtensionActive = false;
            SBM.LockItems = false;

            ActivatorsEnabled = true;
        }

        private bool extensionBarVisible = false;

        private void HideToolbar()
        {
            extensionBarVisible = false;
            ExtensionsGrid.BeginAnimation(Grid.HeightProperty, null);
            ExtensionsGrid.Height = 0;
            ExtensionsToggleRotation.BeginAnimation(RotateTransform.AngleProperty, null);
            ExtensionsToggleRotation.Angle = 0;
        }

        private void ToggleToolbar()
        {
            //Toggle extensionsbar
            if (extensionBarVisible)
            {
                extensionBarVisible = false;

                ExtensionsGrid.BeginAnimation(Grid.HeightProperty, null);
                ExtensionsGrid.Height = 0;
                ExtensionsToggleRotation.BeginAnimation(RotateTransform.AngleProperty, null);
                ExtensionsToggleRotation.Angle = 0;

                PageCounterWrap.Visibility = Visibility.Visible;
            }
            else
            {
                //make visible
                extensionBarVisible = true;
                ExtensionsGrid.BeginAnimation(Grid.HeightProperty, null);
                ExtensionsGrid.Height = 130;
                ExtensionsToggleRotation.BeginAnimation(RotateTransform.AngleProperty, null);
                ExtensionsToggleRotation.Angle = 45;


                //hide page dots 
                PageCounterWrap.Visibility = Visibility.Collapsed;
            }
        }

        private void Grid_MouseEnter(object sender, MouseEventArgs e)
        {
            Grid grid = sender as Grid;

            grid.BeginAnimation(Grid.OpacityProperty, null);
            grid.Opacity = 1.0;

            e.Handled = true;
        }

        private void Grid_MouseLeave(object sender, MouseEventArgs e)
        {
            Grid grid = sender as Grid;

            grid.BeginAnimation(Grid.OpacityProperty, null);
            grid.Opacity = 0.0;

            e.Handled = true;
        }
    }
}