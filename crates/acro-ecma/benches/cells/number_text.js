function run(){let s=0;for(let i=1;i<30000;i++){s+=String(i/3).length+(i*0.1).toFixed(3).length+Number('1'+i+'.5');}return s;}run()
