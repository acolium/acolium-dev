function run(){const k=Symbol('k');const o={[k]:1};let s=0;for(let i=0;i<100000;i++){o[k]=o[k]+1;s+=o[k];}return s;}run()
