function run(){let h=2166136261;for(let i=0;i<300000;i++){h^=i&255;h=Math.imul(h,16777619);h=(h<<5|h>>>27)^(h>>>3);}return h>>>0;}run()
