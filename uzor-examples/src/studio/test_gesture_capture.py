"""Synthetic camera observations. No model files or camera required."""
import unittest
import numpy as np
import gesture_capture as rig


class BodyCaptureTests(unittest.TestCase):
    def clip(self):
        p=np.zeros((20,33,4),dtype=np.float32)
        h=np.zeros((20,2,21,3),dtype=np.float32)
        labels=np.zeros((20,2))
        for side in range(2):
            x=.32+.32*side
            p[:,12-side]=[x,.53,0.,1.]
            p[:,14-side]=[x,.68,-.1,.92]
            p[:,16-side]=[x,.44,-.4,.95]
            # Deliberately reverse the detector order.
            h[:,1-side,:,0]=x
            h[:,1-side,:,1]=np.linspace(.44,.19,21)
            labels[:,1-side]=.98*(1-2*side)
        return p,h,labels

    def test_left_and_right_channels_survive_reordering_and_dropout(self):
        p,h,labels=self.clip()
        h[1::2]=h[1::2,::-1].copy()
        labels[1::2]=labels[1::2,::-1].copy()
        labels[3:]=0
        r=rig.solve(p,h,labels)
        self.assertEqual(r.shape,(20,289))
        self.assertTrue(np.all(r[:3,163]==3200))
        self.assertTrue(np.all(r[:3,226]==6400))
        self.assertEqual(r[3,14],0)
        self.assertEqual(r[3,15],10000)
        self.assertEqual(r[-1,15],0)
        self.assertEqual(r[-1,13],10000)
        self.assertTrue(np.all(r[3:,163:]==0))

    def test_crossed_wrists_follow_pose_and_reject_duplicate_assignment(self):
        p,h,labels=self.clip()
        p[:,[15,16]]=p[:,[16,15]]
        r=rig.solve(p,h,labels)
        self.assertEqual(r[0,163],6400)
        labels[:,1]=0
        r=rig.solve(p,h,labels)
        self.assertEqual(r[0,14]+r[0,83],10000)
        with self.assertRaisesRegex(ValueError,"no visible shoulders"):
            rig.solve(p*0,h,labels)


if __name__=="__main__":
    unittest.main()
